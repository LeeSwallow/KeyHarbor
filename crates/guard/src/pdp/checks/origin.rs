//! Where an item's values may go (`pep::origin`): the frame's origin in a browser.

use super::{Check, UseContext};
use crate::pep::origin;
use keyharbor_domain::denial::DenialReason;

pub struct BrowserOrigin;

impl Check for BrowserOrigin {
    fn check(&self, ctx: &UseContext<'_>) -> Result<(), DenialReason> {
        let to = ctx.to;
        let info = ctx.info;
        origin::allows_browser(
            info.kind.needs_origin_for_browser(),
            info.origin_binding,
            &info.origins,
            to.frame,
        )
    }
}
