//! `browser_login` (R-39): finds the page's username and password inputs and fills the
//! login item's values into them through the same checked path as `fill` — focus, origin,
//! policy, expiry, field kind, navigation — so it opens no new way for a value to leave.
//! Nothing is typed unless every field the item needs was found, and a sign-in that could not
//! be finished (a later field refused, Enter failed) empties the inputs it had filled (#220).

use super::GuardedBrowser;
use anyhow::{Result, anyhow, bail};
use keyharbor_domain::{
    ports::{
        BrowserPort, FrameInspector, PageInput,
        browser::{Page, Target},
    },
    vault::{ItemKind, ItemName, placeholder},
};

/// The refusals when the page lacks an input the item needs.
const NO_PASSWORD_FIELD: &str = "not found: password field";
const NO_USERNAME_FIELD: &str = "not found: username field";

/// What `login` did: which fields it filled, whether it pressed Enter, and the page's URL
/// afterwards (masked). Never a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginOutcome {
    pub filled: Vec<&'static str>,
    pub submitted: bool,
    pub url: String,
}

impl<B: BrowserPort + PageInput + FrameInspector> GuardedBrowser<'_, B> {
    /// Fills `item`'s username (if it has one) and password, then presses Enter in the
    /// password input when `submit`. Returns which fields were filled and the URL after.
    pub async fn login(&mut self, item: &ItemName, submit: bool) -> Result<LoginOutcome> {
        let outcome = self.login_checked(item, submit).await;
        let mut outcome = self.guard.redact_error(outcome)?;
        outcome.url = self.guard.redact_text(outcome.url)?;
        Ok(outcome)
    }

    async fn login_checked(&mut self, item: &ItemName, submit: bool) -> Result<LoginOutcome> {
        let info = self.guard.item_use(self.agent, item)?;
        if info.kind != ItemKind::Login {
            bail!("{} is not a login item", item.as_str());
        }
        let page = self.inner.page().await?;
        let found = self.inner.login_fields(&page).await?;
        let password = found.password.ok_or_else(|| anyhow!(NO_PASSWORD_FIELD))?;
        let mut steps = Vec::new();
        if info.fields.iter().any(|f| f == "username") {
            let username = found.username.ok_or_else(|| anyhow!(NO_USERNAME_FIELD))?;
            steps.push(("username", username));
        }
        steps.push(("password", password));
        let mut filled = Vec::new();
        let mut nodes = Vec::new();
        for (field, node) in steps {
            let template = placeholder(item.as_str(), field);
            if let Err(error) = self.fill_checked(&Target::Ref(node), &template).await {
                self.empty(&page, &nodes).await;
                return Err(error);
            }
            filled.push(field);
            nodes.push(node);
        }
        if submit {
            if let Err(error) = self.inner.press("Enter").await {
                self.empty(&page, &nodes).await;
                return Err(error);
            }
            let _ = self.inner.settle(&page, None).await;
        }
        let url = self.inner.location(&page).await.unwrap_or_default();
        Ok(LoginOutcome {
            filled,
            submitted: submit,
            url,
        })
    }

    /// Empties the inputs a failed sign-in filled, so no value waits in a page nobody is
    /// sending. Best effort: the page may be gone, and then so are the values.
    async fn empty(&mut self, page: &Page, nodes: &[u64]) {
        for node in nodes {
            let _ = self.inner.clear_element(page, *node).await;
        }
    }
}
