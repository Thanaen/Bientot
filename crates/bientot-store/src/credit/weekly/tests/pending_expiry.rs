//! The weeks whose credit or debt still waits for its Friday expiry.

use proptest::prelude::*;

use super::*;

#[test]
fn pending_expiry_weeks_return_oldest_prior_weeks_whose_latest_observed_head_has_credit() {
    let database = TemporaryDatabase::new();
    let stores = stores(&database.connection);
    let december_monday = date(2025, 12, 29);
    let january_monday = date(2026, 1, 5);
    let consumed_monday = date(2026, 8, 24);
    let current_monday = date(2026, 9, 14);
    let after = |day: Date, days: i64| day + Span::new().days(days);
    for revision in [
        Summary {
            earned: 30,
            ..summary(after(december_monday, 4), 1, 450)
        },
        Summary {
            earned: 30,
            ..summary(after(january_monday, 3), 1, 450)
        },
        Summary {
            earned: 30,
            ..summary(consumed_monday, 1, 450)
        },
        Summary {
            applied: 30,
            available: Some(0),
            ..summary(after(consumed_monday, 1), 1, 390)
        },
        Summary {
            earned: 30,
            ..summary(current_monday, 1, 450)
        },
    ] {
        stores.summaries.append(&revision.build()).unwrap();
    }

    let pending = stores
        .weekly
        .read_pending_expiry_weeks(current_monday)
        .unwrap();

    assert_eq!(pending, [december_monday, january_monday]);
}

/// The .NET test also reads with a cancelled token; a synchronous read has none.
#[test]
fn pending_expiry_weeks_use_the_latest_revision() {
    let database = TemporaryDatabase::new();
    let stores = stores(&database.connection);
    stores
        .summaries
        .append(
            &Summary {
                earned: 30,
                ..summary(monday(), 1, 450)
            }
            .build(),
        )
        .unwrap();
    stores
        .summaries
        .append(
            &Summary {
                available: Some(0),
                ..summary(monday(), 2, 420)
            }
            .build(),
        )
        .unwrap();

    assert_eq!(stores.weekly.read_pending_expiry_weeks(day(7)).unwrap(), []);
}

/// A query equivalent to the one `read_pending_expiry_weeks` ran before docs/perf/long-history.md:
/// the latest revision of each weekday, numbered within its week by a window. The tests check
/// the current query against it.
const WINDOWED_PENDING_EXPIRY_WEEKS: &str = "WITH LatestDailyHeads AS (
    SELECT current.WorkdayDate, current.CarryAvailableTicks, current.DebtPending
    FROM DailySummaryRevision AS current
    WHERE current.Revision = (
        SELECT MAX(candidate.Revision)
        FROM DailySummaryRevision AS candidate
        WHERE candidate.WorkdayDate = current.WorkdayDate)
      AND CAST(strftime('%w', current.WorkdayDate) AS INTEGER) BETWEEN 1 AND 5
), WeekdayHeads AS (
    SELECT
        date(
            WorkdayDate,
            printf('-%d days', CAST(strftime('%w', WorkdayDate) AS INTEGER) - 1)
        ) AS WeekStartDate,
        CarryAvailableTicks,
        DebtPending,
        ROW_NUMBER() OVER (
            PARTITION BY date(
                WorkdayDate,
                printf('-%d days', CAST(strftime('%w', WorkdayDate) AS INTEGER) - 1)
            )
            ORDER BY WorkdayDate DESC
        ) AS ObservedOrder
    FROM LatestDailyHeads
)
SELECT WeekStartDate
FROM WeekdayHeads
WHERE ObservedOrder = 1
  AND (CarryAvailableTicks > 0 OR DebtPending = 1)
  AND WeekStartDate < $beforeWeekStartDate
ORDER BY WeekStartDate;";

/// A revision with only what the pending weeks read. The store keeps one revision a day, but the
/// query must not depend on it, so the tests also write several.
fn insert_revision(connection: &Connection, day: Date, revision: i64, carry: i64, debt: bool) {
    connection
        .execute(
            "INSERT OR REPLACE INTO DailySummaryRevision (
    WorkdayDate, Revision, ComputedAtUtc, TimezoneId, InputFingerprint, CreditedTicks,
    ExcludedTicks, UnknownTicks, NominalTargetTicks, EffectiveTargetTicks, CarryAvailableTicks,
    CarryAppliedTicks, CarryEarnedTicks, CarryExpiredTicks, ProjectedDepartureUtc, IndicatorState,
    SourceQuality, HasPendingReview, BreakdownJson, CarryDebtTicks, DebtPending)
VALUES ($day, $revision, '2026-09-07T16:00:00.0000000Z', 'UTC', 'facts', 0, 0, 0, 1, 1, $carry,
    0, 0, 0, NULL, 'Normal', 'Complete', 0, '[]', 0, $debt);",
            named_params! {
                "$day": format_date(day),
                "$revision": revision,
                "$carry": carry,
                "$debt": debt,
            },
        )
        .unwrap();
}

/// The weeks `sql` returns before `before`, and the steps of SQLite's virtual machine it took.
struct Answer {
    weeks: Vec<Date>,
    steps: i32,
}

fn answer(connection: &Connection, sql: &str, before: Date) -> Answer {
    let mut statement = connection.prepare(sql).unwrap();
    let weeks = statement
        .query_map(
            named_params! { "$beforeWeekStartDate": format_date(before) },
            |row| Ok(StoredRow::new(row, history::TABLE).date("WeekStartDate")),
        )
        .unwrap()
        .map(|week| week.unwrap().unwrap())
        .collect();
    let steps = statement.get_status(rusqlite::StatementStatus::VmStep);
    Answer { weeks, steps }
}

/// Seven weeks of revisions: a day, its revision, the credit it holds (often none) and whether
/// it holds debt.
fn history() -> impl Strategy<Value = Vec<(i64, i64, i64, bool)>> {
    prop::collection::vec(
        (
            0i64..49,
            1i64..4,
            prop_oneof![Just(0i64), 1i64..100],
            any::<bool>(),
        ),
        0..40,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn pending_expiry_weeks_agree_with_the_windowed_query(
        revisions in history(),
        before_week in 0i64..8,
    ) {
        let database = TemporaryDatabase::new();
        for (offset, revision, carry, debt) in revisions {
            insert_revision(&database.connection, day(offset), revision, carry, debt);
        }
        let before = day(7 * before_week);

        let pending = WeeklyCreditRepository::new(&database.connection)
            .read_pending_expiry_weeks(before)
            .unwrap();

        let windowed = answer(&database.connection, WINDOWED_PENDING_EXPIRY_WEEKS, before);
        prop_assert_eq!(pending, windowed.weeks);
    }
}

/// Two years of weekdays, each earning credit until the Friday expiry, but the last week stops
/// on Thursday with its credit still to expire. Compared with the windowed query on the same
/// data rather than with a fixed count, so that a SQLite upgrade moves both.
#[test]
fn pending_expiry_weeks_take_under_a_third_of_the_windowed_steps_on_two_years() {
    const WEEKS: i64 = 104;
    let database = TemporaryDatabase::new();
    for week in 0..WEEKS {
        let monday = day(7 * (week - WEEKS));
        let last_weekday = if week == WEEKS - 1 { 3 } else { 4 };
        for weekday in 0..=last_weekday {
            let carry = if weekday < 4 { 100 } else { 0 };
            insert_revision(
                &database.connection,
                monday + Span::new().days(weekday),
                1,
                carry,
                false,
            );
        }
    }

    let windowed = answer(
        &database.connection,
        WINDOWED_PENDING_EXPIRY_WEEKS,
        monday(),
    );
    let current = answer(&database.connection, PENDING_EXPIRY_WEEKS, monday());

    assert_eq!(current.weeks, [day(-7)]);
    assert_eq!(windowed.weeks, current.weeks);
    assert!(
        current.steps * 3 < windowed.steps,
        "{} steps, {} for the windowed query",
        current.steps,
        windowed.steps
    );
}
