use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::OnceLock;

use turso::{Builder, Connection};

use crate::config::{CookieProtectionLevel, ThemeChoice};

/// A history entry as stored in the database.
#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visit_count: i64,
    /// Unix timestamp of the most recent visit (reserved for future display).
    #[allow(dead_code)]
    pub last_visited: i64,
}

/// Sort order for history queries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HistorySort {
    #[default]
    RecentFirst,
    MostVisited,
}

/// Profile directory chosen with `--profile-dir`, if any.
static PROFILE_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Use `dir` as the profile directory instead of the XDG data directory.
///
/// Call before the first [`profile_dir`]; a later call is ignored so the
/// directory cannot change while the browser is running.
pub fn set_profile_dir(dir: PathBuf) {
    if PROFILE_DIR.set(dir).is_err() {
        tracing::warn!("Profile directory already in use; ignoring override");
    }
}

/// Path to the shared profile directory, `--profile-dir` or the XDG data one.
///
/// Creates the directory if it does not exist. Servo uses this path for
/// `cookie_jar.json`, `hsts_list.json`, and `auth_cache.json`.
pub fn profile_dir() -> PathBuf {
    let dir = PROFILE_DIR.get().cloned().unwrap_or_else(|| {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("astrolabe")
    });
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Path to the browser database file inside the profile directory.
pub fn db_path() -> PathBuf {
    profile_dir().join("browser.db")
}

/// Open (or create) the database at `path` and return a ready connection.
///
/// Creates the XDG data directory and schema if they do not exist yet.
pub async fn open(path: PathBuf) -> anyhow::Result<Connection> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let path_str = path
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("non-UTF-8 path: {path:?}"))?;
    connect(path_str).await
}

/// Open an empty database that lives only in memory, for a private window.
pub async fn open_in_memory() -> anyhow::Result<Connection> {
    connect(":memory:").await
}

/// Connect to the database at `path` (or `:memory:`) and create its schema.
async fn connect(path: &str) -> anyhow::Result<Connection> {
    let db = Builder::new_local(path).build().await?;
    let conn = db.connect()?;
    init_schema(&conn).await?;
    Ok(conn)
}

async fn init_schema(conn: &Connection) -> anyhow::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS history (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            url         TEXT    NOT NULL UNIQUE,
            title       TEXT    NOT NULL DEFAULT '',
            visit_count INTEGER NOT NULL DEFAULT 1,
            last_visited INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS bookmarks (
            id     INTEGER PRIMARY KEY AUTOINCREMENT,
            url    TEXT NOT NULL UNIQUE,
            title  TEXT NOT NULL DEFAULT '',
            folder TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE IF NOT EXISTS search_history (
            query         TEXT    NOT NULL PRIMARY KEY,
            last_searched INTEGER NOT NULL,
            search_count  INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE IF NOT EXISTS site_settings (
            domain              TEXT    NOT NULL PRIMARY KEY,
            cookie_protection   TEXT    NOT NULL,
            theme               TEXT    NOT NULL DEFAULT '',
            updated_at          INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS site_permissions (
            domain     TEXT    NOT NULL,
            feature    TEXT    NOT NULL,
            decision   TEXT    NOT NULL,
            updated_at INTEGER NOT NULL,
            PRIMARY KEY (domain, feature)
        );",
    )
    .await?;

    // Migrate databases created before these columns existed. SQLite has no
    // `ADD COLUMN IF NOT EXISTS`, so each statement errors with "duplicate
    // column" on already-migrated databases — that error is expected and ignored.
    let _ = conn
        .execute(
            "ALTER TABLE bookmarks ADD COLUMN folder TEXT NOT NULL DEFAULT ''",
            (),
        )
        .await;
    let _ = conn
        .execute(
            "ALTER TABLE site_settings ADD COLUMN theme TEXT NOT NULL DEFAULT ''",
            (),
        )
        .await;

    Ok(())
}

/// Record a page visit, upserting into history.
///
/// If the URL already exists the visit count is incremented and the title and
/// timestamp are updated. An empty `title` leaves the existing title unchanged.
pub async fn log_visit(conn: Connection, url: String, title: String) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO history (url, title, visit_count, last_visited)
         VALUES (?1, ?2, 1, unixepoch())
         ON CONFLICT(url) DO UPDATE SET
             title        = CASE WHEN excluded.title != '' THEN excluded.title
                                 ELSE history.title END,
             visit_count  = history.visit_count + 1,
             last_visited = excluded.last_visited",
        (url.as_str(), title.as_str()),
    )
    .await?;
    Ok(())
}

/// Record a search query, upserting into search_history.
///
/// Called whenever the user submits a search (not a URL navigation).
pub async fn log_search_query(conn: Connection, query: String) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO search_history (query, last_searched, search_count)
         VALUES (?1, unixepoch(), 1)
         ON CONFLICT(query) DO UPDATE SET
             last_searched = excluded.last_searched,
             search_count  = search_history.search_count + 1",
        [query.as_str()],
    )
    .await?;
    Ok(())
}

/// Query history entries, optionally filtered and sorted.
///
/// `filter` is matched as a substring against both URL and title (case-insensitive
/// via LIKE). Pass an empty string to return all entries up to `limit`.
pub async fn query_history(
    conn: Connection,
    filter: String,
    sort: HistorySort,
    limit: usize,
) -> anyhow::Result<Vec<HistoryEntry>> {
    let order = match sort {
        HistorySort::RecentFirst => "last_visited DESC",
        HistorySort::MostVisited => "visit_count DESC, last_visited DESC",
    };
    let sql = format!(
        "SELECT id, url, title, visit_count, last_visited
         FROM history
         WHERE url LIKE ?1 OR title LIKE ?1
         ORDER BY {order}
         LIMIT ?2"
    );
    let like = format!("%{filter}%");
    let mut rows = conn.query(&sql, (like.as_str(), limit as i64)).await?;
    let mut entries = Vec::new();
    while let Some(row) = rows.next().await? {
        entries.push(HistoryEntry {
            id: row.get(0)?,
            url: row.get(1)?,
            title: row.get(2)?,
            visit_count: row.get(3)?,
            last_visited: row.get(4)?,
        });
    }
    Ok(entries)
}

/// Delete a single history entry by its database id.
pub async fn delete_history_entry(conn: Connection, id: i64) -> anyhow::Result<()> {
    conn.execute("DELETE FROM history WHERE id = ?1", (id,))
        .await?;
    Ok(())
}

/// Delete browsing and search history.
///
/// `within_seconds` clears only entries from the last N seconds (e.g. one hour);
/// `None` clears the entire history.
pub async fn clear_history(conn: Connection, within_seconds: Option<i64>) -> anyhow::Result<()> {
    match within_seconds {
        Some(secs) => {
            conn.execute(
                "DELETE FROM history WHERE last_visited >= unixepoch() - ?1",
                (secs,),
            )
            .await?;
            conn.execute(
                "DELETE FROM search_history WHERE last_searched >= unixepoch() - ?1",
                (secs,),
            )
            .await?;
        }
        None => {
            conn.execute("DELETE FROM history", ()).await?;
            conn.execute("DELETE FROM search_history", ()).await?;
        }
    }
    Ok(())
}

/// Delete every history entry whose URL host equals `domain` or is a subdomain
/// of it. Host matching is done in Rust because the URL host is not a column.
pub async fn clear_history_for_domain(conn: Connection, domain: String) -> anyhow::Result<()> {
    let mut rows = conn.query("SELECT id, url FROM history", ()).await?;
    let mut ids = Vec::new();
    while let Some(row) = rows.next().await? {
        let id: i64 = row.get(0)?;
        let url: String = row.get(1)?;
        if url_host_matches(&url, &domain) {
            ids.push(id);
        }
    }
    for id in ids {
        conn.execute("DELETE FROM history WHERE id = ?1", (id,))
            .await?;
    }
    Ok(())
}

/// True when `url`'s host equals `domain` or is a subdomain of it.
fn url_host_matches(url: &str, domain: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    match parsed.host_str() {
        Some(host) => host == domain || host.ends_with(&format!(".{domain}")),
        None => false,
    }
}

// ── Awesomebar suggestions ────────────────────────────────────────────────────

/// Source of an awesomebar suggestion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SuggestionKind {
    Bookmark,
    History,
    /// Returned by the search engine's autocomplete API.
    Search,
    /// A previously typed search query retrieved from local search history.
    /// The `url` field on the parent `Suggestion` holds the raw query text, not a URL.
    SavedQuery,
}

/// A single awesomebar suggestion shown while the user types in the URL bar.
#[derive(Clone, Debug)]
pub struct Suggestion {
    pub url: String,
    pub title: String,
    pub kind: SuggestionKind,
}

/// Return up to `limit` suggestions matching `input`, bookmarks first.
///
/// Bookmarks are always ranked above history. History entries are ranked by a
/// recency × frequency score. Duplicates (bookmark + history) are deduplicated.
pub async fn query_suggestions(
    conn: Connection,
    input: String,
    limit: usize,
) -> anyhow::Result<Vec<Suggestion>> {
    let like = format!("%{input}%");

    // Bookmarks first.
    let mut rows = conn
        .query(
            "SELECT url, title FROM bookmarks
             WHERE url LIKE ?1 OR title LIKE ?1
             ORDER BY title
             LIMIT ?2",
            (like.as_str(), limit as i64),
        )
        .await?;

    let mut suggestions: Vec<Suggestion> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    while let Some(row) = rows.next().await? {
        let url: String = row.get(0)?;
        let title: String = row.get(1)?;
        seen.insert(url.clone());
        suggestions.push(Suggestion {
            url,
            title,
            kind: SuggestionKind::Bookmark,
        });
    }

    // Saved search queries ranked by recency × frequency.
    if suggestions.len() < limit {
        let mut rows = conn
            .query(
                "SELECT query FROM search_history
                 WHERE query LIKE ?1
                 ORDER BY CAST(search_count AS REAL)
                          / (1.0 + (unixepoch() - last_searched) / 86400.0) DESC
                 LIMIT ?2",
                (like.as_str(), limit as i64),
            )
            .await?;
        while let Some(row) = rows.next().await? {
            if suggestions.len() >= limit {
                break;
            }
            let query: String = row.get(0)?;
            suggestions.push(Suggestion {
                url: query.clone(),
                title: query,
                kind: SuggestionKind::SavedQuery,
            });
        }
    }

    // History ranked by recency × frequency, deduped against bookmarks.
    if suggestions.len() < limit {
        let mut rows = conn
            .query(
                "SELECT url, title FROM history
                 WHERE url LIKE ?1 OR title LIKE ?1
                 ORDER BY CAST(visit_count AS REAL)
                          / (1.0 + (unixepoch() - last_visited) / 86400.0) DESC
                 LIMIT ?2",
                (like.as_str(), limit as i64),
            )
            .await?;
        while let Some(row) = rows.next().await? {
            if suggestions.len() >= limit {
                break;
            }
            let url: String = row.get(0)?;
            if seen.contains(&url) {
                continue;
            }
            let title: String = row.get(1)?;
            suggestions.push(Suggestion {
                url,
                title,
                kind: SuggestionKind::History,
            });
        }
    }

    Ok(suggestions)
}

// ── Bookmarks ─────────────────────────────────────────────────────────────────

/// Reserved `folder` value for sites pinned to the New Tab page. A URL is unique
/// across the bookmarks table, so a site is either a normal bookmark (`folder =
/// ""`) or a pinned site (`folder = "pinned"`), never both at once.
pub const PINNED_FOLDER: &str = "pinned";

/// A bookmark entry as stored in the database.
#[derive(Clone, Debug)]
pub struct BookmarkEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
}

/// Add a bookmark, ignoring duplicates.
pub async fn add_bookmark(conn: Connection, url: String, title: String) -> anyhow::Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO bookmarks (url, title) VALUES (?1, ?2)",
        (url.as_str(), title.as_str()),
    )
    .await?;
    Ok(())
}

/// Pin a site to the New Tab page.
///
/// Stored as a bookmark in the reserved [`PINNED_FOLDER`]. If the URL already
/// exists as a normal bookmark it is moved into the pinned folder in place.
pub async fn add_pinned(conn: Connection, url: String, title: String) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO bookmarks (url, title, folder) VALUES (?1, ?2, ?3)
         ON CONFLICT(url) DO UPDATE SET
             folder = ?3,
             title  = CASE WHEN excluded.title != '' THEN excluded.title
                           ELSE bookmarks.title END",
        (url.as_str(), title.as_str(), PINNED_FOLDER),
    )
    .await?;
    Ok(())
}

/// Unpin a site from the New Tab page. Only removes rows in the pinned folder.
pub async fn remove_pinned(conn: Connection, url: String) -> anyhow::Result<()> {
    conn.execute(
        "DELETE FROM bookmarks WHERE url = ?1 AND folder = ?2",
        (url.as_str(), PINNED_FOLDER),
    )
    .await?;
    Ok(())
}

/// Query the sites pinned to the New Tab page, in the order they were pinned
/// (newest last). `id` is the autoincrement insertion order.
pub async fn query_pinned(conn: Connection) -> anyhow::Result<Vec<BookmarkEntry>> {
    let mut rows = conn
        .query(
            "SELECT id, url, title FROM bookmarks WHERE folder = ?1 ORDER BY id",
            (PINNED_FOLDER,),
        )
        .await?;
    let mut entries = Vec::new();
    while let Some(row) = rows.next().await? {
        entries.push(BookmarkEntry {
            id: row.get(0)?,
            url: row.get(1)?,
            title: row.get(2)?,
        });
    }
    Ok(entries)
}

/// Remove a bookmark by URL.
pub async fn remove_bookmark(conn: Connection, url: String) -> anyhow::Result<()> {
    conn.execute("DELETE FROM bookmarks WHERE url = ?1", (url.as_str(),))
        .await?;
    Ok(())
}

/// Delete a single bookmark by its database id.
pub async fn delete_bookmark_entry(conn: Connection, id: i64) -> anyhow::Result<()> {
    conn.execute("DELETE FROM bookmarks WHERE id = ?1", (id,))
        .await?;
    Ok(())
}

/// Query normal bookmarks filtered by URL or title substring, ordered by title.
///
/// Pinned sites (`folder = "pinned"`) are excluded so they do not clutter the
/// bookmarks drawer; they are shown only on the New Tab page via [`query_pinned`].
pub async fn query_bookmarks(
    conn: Connection,
    filter: String,
) -> anyhow::Result<Vec<BookmarkEntry>> {
    let like = format!("%{filter}%");
    let mut rows = conn
        .query(
            "SELECT id, url, title FROM bookmarks
             WHERE (url LIKE ?1 OR title LIKE ?1) AND folder = ''
             ORDER BY title",
            (like.as_str(),),
        )
        .await?;
    let mut entries = Vec::new();
    while let Some(row) = rows.next().await? {
        entries.push(BookmarkEntry {
            id: row.get(0)?,
            url: row.get(1)?,
            title: row.get(2)?,
        });
    }
    Ok(entries)
}

/// Load the set of all bookmarked URLs (used for the star-icon check).
///
/// Includes pinned sites: they live in the bookmarks table, so the star
/// reflects presence there regardless of folder.
pub async fn load_bookmarked_urls(conn: Connection) -> anyhow::Result<HashSet<String>> {
    let mut rows = conn.query("SELECT url FROM bookmarks", ()).await?;
    let mut urls = HashSet::new();
    while let Some(row) = rows.next().await? {
        urls.insert(row.get::<String>(0)?);
    }
    Ok(urls)
}

// ── Site settings ─────────────────────────────────────────────────────────────

/// Per-domain overrides of browser-wide settings. `None` in a field means the
/// site follows the global setting.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SiteSettings {
    pub cookie_protection: Option<CookieProtectionLevel>,
    pub theme: Option<ThemeChoice>,
}

impl SiteSettings {
    /// True when the site overrides nothing, i.e. its row can be dropped.
    fn is_empty(&self) -> bool {
        self.cookie_protection.is_none() && self.theme.is_none()
    }
}

/// The empty string stands for "no override" in the `site_settings` columns,
/// which are `NOT NULL` and were written before overrides could be absent.
fn cookie_to_db(level: Option<CookieProtectionLevel>) -> &'static str {
    match level {
        Some(CookieProtectionLevel::Standard) => "Standard",
        Some(CookieProtectionLevel::Strict) => "Strict",
        None => "",
    }
}

fn cookie_from_db(value: &str) -> Option<CookieProtectionLevel> {
    match value {
        "Standard" => Some(CookieProtectionLevel::Standard),
        "Strict" => Some(CookieProtectionLevel::Strict),
        _ => None,
    }
}

fn theme_to_db(theme: Option<ThemeChoice>) -> &'static str {
    match theme {
        Some(ThemeChoice::System) => "System",
        Some(ThemeChoice::Light) => "Light",
        Some(ThemeChoice::Dark) => "Dark",
        None => "",
    }
}

fn theme_from_db(value: &str) -> Option<ThemeChoice> {
    match value {
        "System" => Some(ThemeChoice::System),
        "Light" => Some(ThemeChoice::Light),
        "Dark" => Some(ThemeChoice::Dark),
        _ => None,
    }
}

/// Persist a domain's overrides, dropping the row once nothing is overridden.
pub async fn save_site_settings(
    conn: Connection,
    domain: String,
    settings: SiteSettings,
) -> anyhow::Result<()> {
    if settings.is_empty() {
        conn.execute(
            "DELETE FROM site_settings WHERE domain = ?1",
            (domain.as_str(),),
        )
        .await?;
        return Ok(());
    }

    conn.execute(
        "INSERT INTO site_settings (domain, cookie_protection, theme, updated_at)
         VALUES (?1, ?2, ?3, unixepoch())
         ON CONFLICT(domain) DO UPDATE SET
             cookie_protection = excluded.cookie_protection,
             theme             = excluded.theme,
             updated_at        = excluded.updated_at",
        (
            domain.as_str(),
            cookie_to_db(settings.cookie_protection),
            theme_to_db(settings.theme),
        ),
    )
    .await?;
    Ok(())
}

/// Load every domain's overrides.
///
/// The table holds exceptions only, so the whole thing is kept in memory and
/// consulted synchronously — a per-navigation query would answer after the page
/// had already been styled.
pub async fn query_site_settings(conn: Connection) -> anyhow::Result<Vec<(String, SiteSettings)>> {
    let mut rows = conn
        .query(
            "SELECT domain, cookie_protection, theme FROM site_settings",
            (),
        )
        .await?;
    let mut entries = Vec::new();
    while let Some(row) = rows.next().await? {
        entries.push((
            row.get::<String>(0)?,
            SiteSettings {
                cookie_protection: cookie_from_db(&row.get::<String>(1)?),
                theme: theme_from_db(&row.get::<String>(2)?),
            },
        ));
    }
    Ok(entries)
}

// ── Per-site permissions ──────────────────────────────────────────────────────

/// A stored per-site permission grant: which `feature` a `domain` may use and the
/// `decision` (`"allow"` or `"block"`).
#[derive(Clone, Debug)]
pub struct SitePermission {
    pub domain: String,
    pub feature: String,
    pub decision: String,
}

/// Persist a per-site permission decision, upserting on (domain, feature).
pub async fn save_site_permission(
    conn: Connection,
    domain: String,
    feature: String,
    decision: String,
) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO site_permissions (domain, feature, decision, updated_at)
         VALUES (?1, ?2, ?3, unixepoch())
         ON CONFLICT(domain, feature) DO UPDATE SET
             decision   = excluded.decision,
             updated_at = excluded.updated_at",
        (domain.as_str(), feature.as_str(), decision.as_str()),
    )
    .await?;
    Ok(())
}

/// Remove a single per-site permission grant.
pub async fn delete_site_permission(
    conn: Connection,
    domain: String,
    feature: String,
) -> anyhow::Result<()> {
    conn.execute(
        "DELETE FROM site_permissions WHERE domain = ?1 AND feature = ?2",
        (domain.as_str(), feature.as_str()),
    )
    .await?;
    Ok(())
}

/// Remove every per-site permission grant (revoke globally).
pub async fn clear_all_site_permissions(conn: Connection) -> anyhow::Result<()> {
    conn.execute("DELETE FROM site_permissions", ()).await?;
    Ok(())
}

/// Load all per-site permission grants, ordered by domain then feature.
pub async fn query_site_permissions(conn: Connection) -> anyhow::Result<Vec<SitePermission>> {
    let mut rows = conn
        .query(
            "SELECT domain, feature, decision FROM site_permissions
             ORDER BY domain, feature",
            (),
        )
        .await?;
    let mut entries = Vec::new();
    while let Some(row) = rows.next().await? {
        entries.push(SitePermission {
            domain: row.get(0)?,
            feature: row.get(1)?,
            decision: row.get(2)?,
        });
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Open a fresh on-disk database in a unique temp path.
    ///
    /// turso's `Builder::new_local` expects a file path, so each test gets its
    /// own file that is removed first to guarantee a clean schema.
    async fn temp_db() -> anyhow::Result<Connection> {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("astrolabe-test-{}-{n}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        open(path).await
    }

    #[test]
    fn pin_round_trip() -> anyhow::Result<()> {
        pollster::block_on(async {
            let conn = temp_db().await?;
            add_pinned(conn.clone(), "https://a.example/".into(), "A".into()).await?;

            let pinned = query_pinned(conn.clone()).await?;
            assert_eq!(pinned.len(), 1);
            assert_eq!(pinned[0].url, "https://a.example/");

            remove_pinned(conn.clone(), "https://a.example/".into()).await?;
            assert!(query_pinned(conn).await?.is_empty());
            Ok(())
        })
    }

    #[test]
    fn pinned_excluded_from_bookmarks_drawer() -> anyhow::Result<()> {
        pollster::block_on(async {
            let conn = temp_db().await?;
            add_bookmark(
                conn.clone(),
                "https://normal.example/".into(),
                "Normal".into(),
            )
            .await?;
            add_pinned(
                conn.clone(),
                "https://pinned.example/".into(),
                "Pinned".into(),
            )
            .await?;

            // The drawer lists only normal bookmarks…
            let drawer = query_bookmarks(conn.clone(), String::new()).await?;
            assert_eq!(drawer.len(), 1);
            assert_eq!(drawer[0].url, "https://normal.example/");

            // …while the New Tab page lists only pinned ones…
            let pinned = query_pinned(conn.clone()).await?;
            assert_eq!(pinned.len(), 1);
            assert_eq!(pinned[0].url, "https://pinned.example/");

            // …and the star check sees both (they share the bookmarks table).
            let urls = load_bookmarked_urls(conn).await?;
            assert!(urls.contains("https://normal.example/"));
            assert!(urls.contains("https://pinned.example/"));
            Ok(())
        })
    }

    #[test]
    fn pinning_existing_bookmark_moves_it() -> anyhow::Result<()> {
        pollster::block_on(async {
            let conn = temp_db().await?;
            add_bookmark(conn.clone(), "https://x.example/".into(), "X".into()).await?;
            // Pinning a URL that is already a normal bookmark converts it in place.
            add_pinned(conn.clone(), "https://x.example/".into(), "X".into()).await?;

            assert!(
                query_bookmarks(conn.clone(), String::new())
                    .await?
                    .is_empty()
            );
            assert_eq!(query_pinned(conn).await?.len(), 1);
            Ok(())
        })
    }

    #[test]
    fn schema_migration_is_idempotent() -> anyhow::Result<()> {
        pollster::block_on(async {
            // open() already ran init_schema once; running it again must not fail
            // even though the `folder` column already exists.
            let conn = temp_db().await?;
            init_schema(&conn).await?;
            init_schema(&conn).await?;
            Ok(())
        })
    }

    #[test]
    fn in_memory_database_keeps_data_while_open() -> anyhow::Result<()> {
        pollster::block_on(async {
            let conn = open_in_memory().await?;
            log_visit(conn.clone(), "https://a.example/".into(), "A".into()).await?;
            add_bookmark(conn.clone(), "https://b.example/".into(), "B".into()).await?;

            let history =
                query_history(conn.clone(), String::new(), HistorySort::default(), 10).await?;
            assert_eq!(history.len(), 1);
            assert_eq!(history[0].url, "https://a.example/");
            assert!(
                load_bookmarked_urls(conn.clone())
                    .await?
                    .contains("https://b.example/")
            );

            // A second private window starts empty.
            let other = open_in_memory().await?;
            assert!(
                query_history(other, String::new(), HistorySort::default(), 10)
                    .await?
                    .is_empty()
            );
            Ok(())
        })
    }

    #[test]
    fn host_matching_covers_subdomains_only() {
        assert!(url_host_matches("https://example.com/path", "example.com"));
        assert!(url_host_matches("https://www.example.com/", "example.com"));
        assert!(url_host_matches("http://a.b.example.com", "example.com"));
        // A different registrable domain that merely ends in the same letters
        // must not match.
        assert!(!url_host_matches("https://notexample.com/", "example.com"));
        assert!(!url_host_matches("https://example.org/", "example.com"));
        assert!(!url_host_matches("not a url", "example.com"));
    }

    #[test]
    fn clear_history_all_empties_history_and_search() -> anyhow::Result<()> {
        pollster::block_on(async {
            let conn = temp_db().await?;
            log_visit(conn.clone(), "https://a.example/".into(), "A".into()).await?;
            log_search_query(conn.clone(), "rust".into()).await?;

            clear_history(conn.clone(), None).await?;

            assert!(
                query_history(conn.clone(), String::new(), HistorySort::default(), 10)
                    .await?
                    .is_empty()
            );
            let mut rows = conn
                .query("SELECT COUNT(*) FROM search_history", ())
                .await?;
            let count: i64 = rows.next().await?.expect("count row").get(0)?;
            assert_eq!(count, 0);
            Ok(())
        })
    }

    #[test]
    fn site_permissions_round_trip_and_revoke() -> anyhow::Result<()> {
        pollster::block_on(async {
            let conn = temp_db().await?;
            save_site_permission(
                conn.clone(),
                "example.com".into(),
                "camera".into(),
                "allow".into(),
            )
            .await?;
            save_site_permission(
                conn.clone(),
                "other.com".into(),
                "geolocation".into(),
                "block".into(),
            )
            .await?;
            // Upsert: a second decision for the same (domain, feature) replaces it.
            save_site_permission(
                conn.clone(),
                "example.com".into(),
                "camera".into(),
                "block".into(),
            )
            .await?;

            let grants = query_site_permissions(conn.clone()).await?;
            assert_eq!(grants.len(), 2);
            let camera = grants
                .iter()
                .find(|g| g.domain == "example.com" && g.feature == "camera")
                .expect("camera grant");
            assert_eq!(camera.decision, "block");

            delete_site_permission(conn.clone(), "example.com".into(), "camera".into()).await?;
            assert_eq!(query_site_permissions(conn.clone()).await?.len(), 1);

            clear_all_site_permissions(conn.clone()).await?;
            assert!(query_site_permissions(conn).await?.is_empty());
            Ok(())
        })
    }

    /// The overrides of the single domain expected to be stored.
    async fn only_entry(conn: Connection, domain: &str) -> anyhow::Result<SiteSettings> {
        let entries = query_site_settings(conn).await?;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, domain);
        Ok(entries[0].1)
    }

    #[test]
    fn site_settings_round_trip_each_override_separately() -> anyhow::Result<()> {
        pollster::block_on(async {
            let conn = temp_db().await?;
            let domain = "example.com".to_owned();

            // An unknown domain overrides nothing.
            assert!(query_site_settings(conn.clone()).await?.is_empty());

            // A theme-only override leaves cookie protection on the global default.
            save_site_settings(
                conn.clone(),
                domain.clone(),
                SiteSettings {
                    cookie_protection: None,
                    theme: Some(ThemeChoice::Dark),
                },
            )
            .await?;
            let loaded = only_entry(conn.clone(), &domain).await?;
            assert_eq!(loaded.theme, Some(ThemeChoice::Dark));
            assert_eq!(loaded.cookie_protection, None);

            // Adding the other override keeps the first one.
            save_site_settings(
                conn.clone(),
                domain.clone(),
                SiteSettings {
                    cookie_protection: Some(CookieProtectionLevel::Strict),
                    theme: Some(ThemeChoice::Dark),
                },
            )
            .await?;
            let loaded = only_entry(conn.clone(), &domain).await?;
            assert_eq!(
                loaded,
                SiteSettings {
                    cookie_protection: Some(CookieProtectionLevel::Strict),
                    theme: Some(ThemeChoice::Dark),
                }
            );

            // Clearing both drops the row entirely.
            save_site_settings(conn.clone(), domain.clone(), SiteSettings::default()).await?;
            let mut rows = conn.query("SELECT COUNT(*) FROM site_settings", ()).await?;
            let count: i64 = rows.next().await?.expect("count row").get(0)?;
            assert_eq!(count, 0);
            Ok(())
        })
    }

    #[test]
    fn site_settings_are_kept_per_domain() -> anyhow::Result<()> {
        pollster::block_on(async {
            let conn = temp_db().await?;
            save_site_settings(
                conn.clone(),
                "a.example".into(),
                SiteSettings {
                    cookie_protection: None,
                    theme: Some(ThemeChoice::Light),
                },
            )
            .await?;

            // Only the domain that was written is listed at all.
            let entries = query_site_settings(conn).await?;
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].0, "a.example");
            Ok(())
        })
    }

    #[test]
    fn clear_history_for_domain_keeps_other_sites() -> anyhow::Result<()> {
        pollster::block_on(async {
            let conn = temp_db().await?;
            log_visit(conn.clone(), "https://www.target.com/a".into(), "T".into()).await?;
            log_visit(conn.clone(), "https://keep.com/b".into(), "K".into()).await?;

            clear_history_for_domain(conn.clone(), "target.com".into()).await?;

            let remaining = query_history(conn, String::new(), HistorySort::default(), 10).await?;
            assert_eq!(remaining.len(), 1);
            assert_eq!(remaining[0].url, "https://keep.com/b");
            Ok(())
        })
    }
}
