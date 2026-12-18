//! Statements kept compiled on their connection. Compiling a statement took about 40 % of a
//! refresh (docs/perf/long-history.md), and the store runs the same few dozen statements again and
//! again, so it takes them from the connection's cache instead of compiling them each time.

use rusqlite::config::DbConfig;
use rusqlite::{Connection, Params, Row};

/// How many compiled statements a connection keeps: more than the store has, so that none is
/// evicted and compiled again.
const CACHE_CAPACITY: usize = 64;

/// Lets `connection` keep its statements compiled between two runs.
///
/// SQLite marks a statement to be compiled again whenever a parameter changes if the value could
/// change the query plan: `Source = $source` beside an index on another column is enough. The
/// statement cache clears the parameters of every statement it takes back, so such a statement
/// was compiled again at each run, cached or not. The query planner stability guarantee keeps one
/// plan per statement instead; the store has no statistics tables, so its plans never depended on
/// the values anyway.
pub(crate) fn keep_compiled(connection: &Connection) -> rusqlite::Result<()> {
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_QPSG, true)?;
    connection.set_prepared_statement_cache_capacity(CACHE_CAPACITY);
    Ok(())
}

/// [`Connection::query_row`] and [`Connection::execute`] through the statement cache, like
/// [`Connection::prepare_cached`].
pub(crate) trait CachedStatements {
    fn cached_query_row<T, P, F>(&self, sql: &str, params: P, f: F) -> rusqlite::Result<T>
    where
        P: Params,
        F: FnOnce(&Row<'_>) -> rusqlite::Result<T>;

    fn cached_execute<P: Params>(&self, sql: &str, params: P) -> rusqlite::Result<usize>;
}

impl CachedStatements for Connection {
    fn cached_query_row<T, P, F>(&self, sql: &str, params: P, f: F) -> rusqlite::Result<T>
    where
        P: Params,
        F: FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    {
        self.prepare_cached(sql)?.query_row(params, f)
    }

    fn cached_execute<P: Params>(&self, sql: &str, params: P) -> rusqlite::Result<usize> {
        self.prepare_cached(sql)?.execute(params)
    }
}
