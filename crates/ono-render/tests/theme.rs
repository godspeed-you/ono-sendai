//! One theme language for the rich projection (v0.7 §9.3, §36.7, §50 "a second theme DSL";
//! ADR-0332, ADR-1133, ADR-1171).
//!
//! The rich renderer paints through `ui.*` tokens and nothing else, so every role it uses — the
//! three v0.7 added beside spec §44's (identity, risk, unknown) among them — is styled by the same
//! `[tokens]` file every earlier token is, and a token no theme file can name does not exist.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a failed precondition in a test should abort the test loudly"
)]

use ono_render::{Color, Presentation, Theme, Token};

#[test]
fn should_load_every_new_token_from_the_one_theme_format() {
    let file = "extends = \"ono\"\n[tokens]\n\
                \"ui.identity\" = { color = 33, bold = false }\n\
                \"ui.risk\" = { color = 196, marker = \"RISK\" }\n\
                \"ui.unknown\" = { color = 245, marker = \"??\" }\n";
    let theme = Theme::parse("mine", file).expect("the three v0.7 tokens in the one format");
    assert_eq!(theme.style(Token::Identity).colour(), Color::Indexed(33));
    assert_eq!(theme.style(Token::Risk).colour(), Color::Indexed(196));
    assert_eq!(
        theme.mark("HIGH", Token::Risk, Presentation::Plain),
        "RISK HIGH"
    );
    assert_eq!(theme.mark("x", Token::Unknown, Presentation::Plain), "?? x");
    // Every token the renderer can paint is one a theme file can name, by the name it is shown by.
    for token in Token::ALL {
        let file = format!("[tokens]\n\"{}\" = {{ color = 7 }}\n", token.name());
        Theme::parse("one", &file)
            .unwrap_or_else(|error| panic!("`{}` cannot be themed: {error:?}", token.name()));
    }
    // And there is no second format: a theme file is TOML with `extends` and `[tokens]` only.
    assert!(Theme::parse("other", "[styles]\nrisk = \"red\"\n").is_err());
}
