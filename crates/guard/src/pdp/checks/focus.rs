//! Text typed while the focus is not on something that takes text (a frame host, a button,
//! the body) could land anywhere (C2). A `<select>` takes a chosen option (`browser_select`).

use super::{Check, UseContext};
use keyharbor_domain::denial::DenialReason;

pub struct TakesText;

impl Check for TakesText {
    fn check(&self, ctx: &UseContext<'_>) -> Result<(), DenialReason> {
        let unfit = ctx
            .to
            .element
            .is_some_and(|e| !e.takes_text() && !e.is_select());
        if unfit {
            Err(DenialReason::Focus)
        } else {
            Ok(())
        }
    }
}
