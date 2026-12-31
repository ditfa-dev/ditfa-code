use pretty_assertions::assert_eq;

use super::*;

fn local_url(ditfa_streamlined_login: bool) -> Url {
    let LoginSuccessRedirect::Local(url) = compose_success_url(
        /*port*/ 1455,
        ditfa_streamlined_login,
        &LoginSuccessPage::default(),
    ) else {
        panic!("expected local success redirect");
    };
    Url::parse(&url).expect("success URL should parse")
}

#[test]
fn compose_success_url_uses_local_page_by_default() {
    let url = local_url(/*ditfa_streamlined_login*/ false);

    assert_eq!(url.host_str(), Some("localhost"));
    assert_eq!(url.path(), "/success");
    assert_eq!(url.query(), None);
}

#[test]
fn compose_success_url_uses_streamlined_local_page_when_requested() {
    let url = local_url(/*ditfa_streamlined_login*/ true);

    assert_eq!(
        url.query_pairs()
            .find(|(key, _)| key == "ditfa_streamlined_login")
            .map(|(_, value)| value.into_owned()),
        Some("true".to_string())
    );
}

#[test]
fn compose_success_url_uses_hosted_page_when_requested() {
    assert_eq!(
        compose_success_url(
            /*port*/ 1455,
            /*ditfa_streamlined_login*/ false,
            &LoginSuccessPage::Hosted {
                url: Url::parse(DITFA_OPEN_APP_URL).expect("open app URL should parse"),
                app_brand: LoginSuccessPageBrand::Chatgpt,
            },
        ),
        LoginSuccessRedirect::Hosted(
            "https://chat.ditfa.com/ditfa/open-app?source=login&app_brand=chatgpt".to_string()
        )
    );
}

#[test]
fn compose_success_url_never_carries_tokens_or_account_details() {
    for streamlined in [false, true] {
        let url = local_url(streamlined);
        let keys: Vec<String> = url.query_pairs().map(|(key, _)| key.into_owned()).collect();
        assert!(
            keys.iter().all(|key| key == "ditfa_streamlined_login"),
            "unexpected success URL parameters: {keys:?}"
        );
    }
}
