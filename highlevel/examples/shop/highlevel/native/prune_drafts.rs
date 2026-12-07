//! The native function `prune_drafts`, declared in highlevel/ as:
//!
//! ```text
//! native fn prune_drafts(older_than_days: integer) -> integer
//! ```
//!
//! It deletes the draft orders made more than so many days ago, and says how many.

use laravel::db::col;
use laravel::time::{Dates, ToSpan};

use crate::highlevel::Moment;
use crate::models::Order;

pub async fn prune_drafts(older_than_days: i64) -> laravel::Result<i64> {
    let before = Moment::of(laravel::now().minus(older_than_days.days()).timestamp());
    let removed = Order::query()
        .filter(col("status").eq("draft"))
        .filter(col("created_at").lt(before))
        .delete()
        .await?;
    Ok(i64::try_from(removed).unwrap_or(i64::MAX))
}
