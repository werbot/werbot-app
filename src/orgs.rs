use serde::Serialize;

use crate::cli::{Organization, Organizations};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrgView {
    pub id: String,
    pub name: String,
    pub role: String,
    pub current: bool,
}

impl From<Organization> for OrgView {
    fn from(org: Organization) -> Self {
        Self {
            id: org.id,
            name: org.name,
            role: org.role,
            current: org.current,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrgsView {
    pub server: String,
    pub loading: bool,
    pub organizations: Vec<OrgView>,
    pub restricted: bool,
    pub error: Option<String>,
}

impl OrgsView {
    pub fn loading(server: impl Into<String>) -> Self {
        Self {
            server: server.into(),
            loading: true,
            organizations: Vec::new(),
            restricted: false,
            error: None,
        }
    }

    pub fn loaded(server: impl Into<String>, organizations: Organizations) -> Self {
        Self {
            server: server.into(),
            loading: false,
            organizations: organizations
                .organizations
                .into_iter()
                .map(OrgView::from)
                .collect(),
            restricted: organizations.restricted,
            error: None,
        }
    }

    pub fn fail(&mut self, error: impl Into<String>) {
        self.loading = false;
        self.error = Some(error.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_view_is_empty_and_spinning() {
        let view = OrgsView::loading("https://w.example.com");
        assert_eq!(view.server, "https://w.example.com");
        assert!(view.loading);
        assert!(view.organizations.is_empty());
        assert!(!view.restricted);
        assert!(view.error.is_none());
    }

    #[test]
    fn loaded_view_maps_organizations() {
        let view = OrgsView::loaded(
            "https://w.example.com",
            Organizations {
                organizations: vec![Organization {
                    id: "org-1".into(),
                    name: "Acme".into(),
                    role: "owner".into(),
                    state: "active".into(),
                    current: true,
                }],
                restricted: true,
            },
        );
        assert!(!view.loading);
        assert!(view.restricted);
        assert_eq!(
            view.organizations,
            vec![OrgView {
                id: "org-1".into(),
                name: "Acme".into(),
                role: "owner".into(),
                current: true,
            }]
        );
    }

    #[test]
    fn fail_stops_loading_and_sets_error() {
        let mut view = OrgsView::loading("https://w.example.com");
        view.fail("denied");
        assert!(!view.loading);
        assert_eq!(view.error.as_deref(), Some("denied"));
    }
}
