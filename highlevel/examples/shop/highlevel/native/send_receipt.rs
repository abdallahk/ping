//! The native function `send_receipt`, declared in highlevel/ as:
//!
//! ```text
//! native fn send_receipt(order: Order)
//! ```
//!
//! It emails the order's customer a receipt.

use laravel::mail::{self, Message};

use crate::highlevel::steps::related;
use crate::models::{Customer, Order};

pub async fn send_receipt(order: &Order) -> laravel::Result<()> {
    let Some(customer) = related(Customer::query(), order.customer_id).await? else {
        return Ok(());
    };
    let receipt = Message::new()
        .subject(format!("Receipt {}", order.number))
        .text(format!("Thank you for order {}.", order.number));
    mail::to(customer.email.as_str()).send(receipt).await?;
    Ok(())
}
