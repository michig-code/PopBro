//! Window scoping. PopBro has one normal window ("main": UI webview "ui",
//! tab webviews `tab-{id}`) and any number of private windows
//! (`private-{n}`: UI webview `pui-{n}`, tab webviews `ptab-{n}-{id}`).
//! Tab ids are only unique per window, so everything keyed by tab uses the
//! webview label, and every event goes to the owning window's UI webview.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WinCtx {
    pub window: String,
    pub ui: String,
    prefix: String,
    /// `Some(n)` for private window n.
    pub private: Option<u32>,
}

/// One tab webview, as the blocker / script guard / private mode see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabRef {
    pub id: u32,
    pub label: String,
    pub ui: String,
    pub private: Option<u32>,
}

impl WinCtx {
    pub fn main() -> Self {
        WinCtx { window: "main".into(), ui: "ui".into(), prefix: "tab-".into(), private: None }
    }

    pub fn private(n: u32) -> Self {
        WinCtx {
            window: format!("private-{n}"),
            ui: format!("pui-{n}"),
            prefix: format!("ptab-{n}-"),
            private: Some(n),
        }
    }

    /// Context of a trusted UI webview ("ui" / "pui-{n}"); None for anything else.
    pub fn from_ui(label: &str) -> Option<Self> {
        if label == "ui" {
            return Some(Self::main());
        }
        label.strip_prefix("pui-")?.parse::<u32>().ok().map(Self::private)
    }

    pub fn tab_label(&self, id: u32) -> String {
        format!("{}{id}", self.prefix)
    }

    /// Tab id if `label` is one of this window's tab webviews.
    pub fn tab_id(&self, label: &str) -> Option<u32> {
        label.strip_prefix(&self.prefix)?.parse().ok()
    }

    pub fn tab(&self, id: u32) -> TabRef {
        TabRef { id, label: self.tab_label(id), ui: self.ui.clone(), private: self.private }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoping() {
        let m = WinCtx::main();
        let p = WinCtx::private(1);
        assert_eq!(WinCtx::from_ui("ui"), Some(m.clone()));
        assert_eq!(WinCtx::from_ui("pui-1"), Some(p.clone()));
        assert_eq!(WinCtx::from_ui("pui-x"), None);
        assert_eq!(WinCtx::from_ui("tab-1"), None);
        assert_eq!(m.tab_label(3), "tab-3");
        assert_eq!(p.tab_label(3), "ptab-1-3");
        assert_eq!(m.tab_id("tab-3"), Some(3));
        assert_eq!(m.tab_id("ptab-1-3"), None);
        assert_eq!(p.tab_id("ptab-1-3"), Some(3));
        assert_eq!(p.tab_id("ptab-12-3"), None);
        assert_eq!(WinCtx::private(12).tab_id("ptab-12-3"), Some(3));
        assert_eq!(p.window, "private-1");
    }
}
