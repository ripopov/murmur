use super::{BrowserLaunch, Mode, Page};
use crate::Murmur;
use gpui_kit::{
    Entity, FontWeight, Window,
    assets::IconName as I,
    component::{
        ActiveTheme, Disableable, Icon, Sizable,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        h_flex,
        input::{Input, InputState},
        v_flex,
    },
    div, linear_color_stop, linear_gradient,
    prelude::*,
    px, relative, rgb, rgba,
};
use murmur_core::auth::{Signup, Topic};

impl Page {
    const fn title(self) -> &'static str {
        match self {
            Self::Password | Self::Token => "Sign in",
            Self::Create => "Create your account",
            Self::Request(Topic::Password) => "Forgot password?",
            Self::Confirm(Topic::Password) => "Reset password",
            Self::Request(Topic::Email) => "Request verification",
            Self::Confirm(Topic::Email) => "Verify your email",
            Self::Request(Topic::Guest) => "Guest sign-in",
            Self::Confirm(Topic::Guest) => "Use your guest link",
            Self::Browser => "Finish browser sign-in",
        }
    }
    const fn submit(self) -> &'static str {
        match self {
            Self::Password | Self::Token | Self::Confirm(Topic::Guest) | Self::Browser => "Sign in",
            Self::Create => "Create account",
            Self::Request(Topic::Password) => "Send reset link",
            Self::Request(Topic::Email) => "Send verification email",
            Self::Request(Topic::Guest) => "Email me a guest link",
            Self::Confirm(Topic::Password) => "Set new password",
            Self::Confirm(Topic::Email) => "Verify email",
        }
    }
}

fn brand() -> impl IntoElement {
    h_flex()
        .gap_3()
        .child(
            h_flex()
                .justify_center()
                .rounded_xl()
                .size(px(44.))
                .bg(rgb(0x005e_e1cd))
                .text_color(rgb(0x000b_2730))
                .child(Icon::new(I::AudioLines).with_size(px(29.))),
        )
        .child(
            div()
                .text_color(rgb(0x00ed_f2fa))
                .text_2xl()
                .font_weight(FontWeight::BOLD)
                .child("Murmur"),
        )
}
fn cover() -> impl IntoElement {
    // Match the audio-lines mark at every scale without embedded artwork.
    v_flex()
        .relative()
        .h_full()
        .w(relative(0.42))
        .max_w(px(580.))
        .overflow_hidden()
        .bg(linear_gradient(
            152.,
            linear_color_stop(rgb(0x000d_1727), 0.),
            linear_color_stop(rgb(0x000d_3841), 1.),
        ))
        .p_10()
        .justify_between()
        .child(brand())
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .items_center()
                .children([190., 282., 387., 503., 638.].into_iter().map(|d| {
                    div()
                        .absolute()
                        .left(relative(0.5))
                        .top(relative(0.5))
                        .ml(px(-d / 2.))
                        .mt(px(-d / 2.))
                        .size(px(d))
                        .rounded_full()
                        .border_1()
                        .border_color(rgba(0x68de_cc22))
                }))
                .child(h_flex().gap(px(5.)).children((-25_i16..=25).map(|i| {
                    let x = f32::from(i);
                    let height = (x * 0.52).cos().abs().mul_add(82., 10.) * (1. - x.abs() / 29.);
                    div()
                        .flex_shrink_0()
                        .w(px(5.))
                        .h(px(height.max(4.)))
                        .rounded_full()
                        .bg(if i.abs() <= 5 {
                            rgb(0x00a2_f7dd)
                        } else {
                            rgb(0x005e_e1cd)
                        })
                        .opacity((1. - x.abs() / 26.).max(0.12))
                }))),
        )
        .child(
            v_flex()
                .gap_1()
                .text_color(rgb(0x00d9_eaf2))
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Mattermost for desktop"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(0x00a2_bfc7))
                        .child(concat!("Murmur ", env!("CARGO_PKG_VERSION"))),
                ),
        )
}

pub fn field(text: impl Into<String>, input: Input) -> impl IntoElement {
    let label = text.into();
    v_flex()
        .gap_1()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(label.clone()),
        )
        .child(input.aria_label(label))
}
pub(super) fn help<T: Into<String>>(text: T, cx: &Context<Murmur>) -> impl IntoElement + use<T> {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}
impl Murmur {
    pub(super) fn auth_input(&self, field: &Entity<InputState>) -> Input {
        Input::new(field).disabled(self.signing_in())
    }
    fn credential_input(&self, field: &Entity<InputState>, cx: &Context<Self>) -> Input {
        Input::new(field).disabled(self.signing_in() || self.auth.waiting_for_http(cx))
    }

    fn page_link(&self, label: &'static str, page: Page, cx: &Context<Self>) -> Button {
        Button::new(label)
            .tab_index(7)
            .small()
            .link()
            .label(label)
            .disabled(self.signing_in())
            .on_click(cx.listener(move |v, _, w, cx| v.auth_page(page, w, cx)))
    }
    fn auth_methods(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let form = &self.auth;
        let method = if form
            .site
            .as_ref()
            .is_some_and(|s| !s.password && !s.providers.is_empty())
        {
            "Single sign-on"
        } else {
            "Password"
        };
        h_flex()
            .w_full()
            .rounded_lg()
            .bg(cx.theme().sidebar)
            .p_1()
            .gap_1()
            .children(
                [(method, Page::Password), ("Access token", Page::Token)]
                    .into_iter()
                    .map(|(label, page)| {
                        Button::new(label)
                            .tab_index(6)
                            .label(label)
                            .small()
                            .ghost()
                            .flex_1()
                            .disabled(self.signing_in())
                            .when(form.page == page, |b| {
                                b.bg(cx.theme().secondary)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().primary)
                            })
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.auth_page(page, w, cx);
                            }))
                    }),
            )
    }
    fn access_header(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let form = &self.auth;
        let server = form.address(cx).unwrap_or_default();
        let site = form
            .site
            .as_ref()
            .map_or_else(String::new, |s| s.name.clone());
        v_flex()
            .gap_3()
            .when(!form.page.main(), |d| {
                d.child(
                    h_flex().child(
                        Button::new("auth-back")
                            .ghost()
                            .small()
                            .icon(I::ArrowLeft)
                            .label("Back to sign in")
                            .disabled(self.signing_in())
                            .on_click(
                                cx.listener(|v, _, w, cx| v.auth_page(Page::Password, w, cx)),
                            ),
                    ),
                )
            })
            .child(h_flex().justify_between()
                .child(div().text_3xl().font_weight(FontWeight::BOLD).child(
                if form.edit.is_some() && form.page.main() {
                    "Edit server"
                } else if form.paused() && form.page.main() {
                    "Connect to server"
                } else if form.bound.is_some() && form.page.main() {
                    "Sign in again"
                } else {
                    form.page.title()
                },
            ))
                .when(form.page.main() && form.bound.is_none(), |d| d.child(self.options_button(cx))))
            .map(|d| {
                if form.page.main() {
                    d.child(
                        v_flex()
                            .gap_1()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .child("Server address"),
                                    )
                                    .child(
                                        div()
                                            .max_w(relative(0.6))
                                            .truncate()
                                            .text_sm()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(if form.lookup.is_some() {
                                                "Checking…".to_owned()
                                            } else {
                                                site
                                            }),
                                    ),
                            )
                            .child(
                                self.auth_input(&form.server)
                                    .disabled(self.signing_in() || (form.bound.is_some() && form.edit.is_none()))
                                    .aria_label("Server address")
                                    .prefix(Icon::new(I::Globe).small())
                                    .tab_index(1),
                            ),
                    )
                    .when_some(form.legacy_http(cx), |d, server| d.child(self.http_warning(server, cx)))
                    .when(form.options.open && form.bound.is_none(), |d| d.child(self.sign_in_options(cx)))
                    .when_some(form.edit.as_ref(), |d, edit| d
                        .child(field("Server user ID", Input::new(&edit.id).readonly(true).tab_index(9)))
                        .child(help("Sign in again to verify this account before saving the new address or login.", cx)))
                    .child(self.auth_methods(cx))
                } else {
                    d.child(
                        div()
                            .text_sm()
                            .truncate()
                            .text_color(cx.theme().muted_foreground)
                            .child(server),
                    )
                }
            })
    }
    fn password_fields(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let form = &self.auth;
        let hint = form
            .site
            .as_ref()
            .map_or_else(|| "Username or email".into(), |s| s.hint.clone());
        let reset = form.legacy_http(cx).is_none() && form.site.as_ref().is_none_or(|s| s.reset);
        let reset_url = form.site.as_ref().and_then(|s| s.reset_url.clone());
        v_flex()
            .gap_3()
            .child(field(
                hint,
                self.credential_input(&form.user, cx)
                    .prefix(Icon::new(I::UserRound).small())
                    .tab_index(2),
            ))
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        h_flex()
                            .justify_between()
                            .h(px(22.))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("Password"),
                            )
                            .when(reset, |b| {
                                b.child(reset_url.map_or_else(
                                    || {
                                        self.page_link(
                                            "Forgot password?",
                                            Page::Request(Topic::Password),
                                            cx,
                                        )
                                    },
                                    |url| {
                                        Button::new("reset-external")
                                            .tab_index(7)
                                            .link()
                                            .small()
                                            .label("Forgot password?")
                                            .icon(I::ArrowUpRight)
                                            .on_click(move |_, _, cx| cx.open_url(&url))
                                    },
                                ))
                            }),
                    )
                    .child(
                        self.credential_input(&form.password, cx)
                            .aria_label("Password")
                            .mask_toggle()
                            .prefix(Icon::new(I::LockKeyhole).small())
                            .tab_index(3),
                    ),
            )
            .when(form.challenge, |b| {
                b.child(field(
                    "Authentication code",
                    self.auth_input(&form.code).tab_index(4),
                ))
            })
    }
    fn account_creation(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let form = &self.auth;
        v_flex()
            .gap_3()
            .child(field("Email", self.auth_input(&form.email).tab_index(1)))
            .child(field("Username", self.auth_input(&form.user).tab_index(2)))
            .child(field(
                "Password",
                self.auth_input(&form.password).mask_toggle().tab_index(3),
            ))
            .when_some(form.site.as_ref(), |d, site| {
                d.child(help(&site.password_hint, cx))
                    .child(field(
                        if site.signup == Signup::Invitation {
                            "Invitation link"
                        } else {
                            "Invitation link (optional)"
                        },
                        self.auth_input(&form.link).tab_index(4),
                    ))
                    .when(site.terms.is_some() || site.privacy.is_some(), |b| {
                        b.child(
                            h_flex().flex_wrap().gap_2().children(
                                [
                                    ("Terms of service", site.terms.clone()),
                                    ("Privacy policy", site.privacy.clone()),
                                ]
                                .into_iter()
                                .filter_map(|(label, url)| {
                                    url.map(|link| {
                                        Button::new(label)
                                            .link()
                                            .small()
                                            .label(label)
                                            .icon(I::ArrowUpRight)
                                            .on_click(move |_, _, cx| cx.open_url(&link))
                                    })
                                }),
                            ),
                        )
                        .child(
                            Checkbox::new("accept-legal")
                                .checked(form.consent)
                                .label("I agree to the server’s terms and policies")
                                .tab_stop(true)
                                .on_change(cx.listener(|v, state: &bool, _, cx| {
                                    v.auth.consent = *state;
                                    cx.notify();
                                })),
                        )
                    })
            })
    }
    fn recovery(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let form = &self.auth;
        v_flex().gap_3().map(|d|match form.page{
            Page::Request(topic)=>d
                .child(field("Email",self.auth_input(&form.email).prefix(Icon::new(I::Mail).small())))
                .child(h_flex().child(self.page_link("I already have a link",Page::Confirm(topic),cx))),
            Page::Confirm(topic)=>d
                .child(field("Link or code from your email",self.auth_input(&form.link).tab_index(1)))
                .when(topic==Topic::Password,|d|d
                    .child(field("New password",self.auth_input(&form.password).mask_toggle().tab_index(2)))
                    .when_some(form.site.as_ref(),|b,s|b.child(help(&s.password_hint,cx)))
                    .child(field("Confirm password",self.auth_input(&form.repeat).mask_toggle().tab_index(3))))
                .child(h_flex().child(self.page_link("Request another link",Page::Request(topic),cx))),
            Page::Browser=>d.when_some(form.browser.as_ref(),|d,browser|{
                let provider=&browser.provider;
                let name=if provider.title == provider.service {provider.title.clone()} else {format!("{} ({})",provider.title,provider.service)};
                d.child(help(format!("Continue with {name}. If Murmur doesn’t reopen, paste the final address here. Keep it private."),cx))
                    .child(field("Return link or Mattermost error page",self.auth_input(&form.link).tab_index(1)))
            }),
            _=>d,
        })
    }

    fn browser_options(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let busy = self.signing_in();
        v_flex()
            .gap_2()
            .pt_3()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("Sign-in options"))
            .child(help("Open a copied link in your work browser or a private window. Only the latest link works.", cx))
            .when(self.auth.browser.as_ref().is_some_and(murmur_core::auth::Browser::supports_hint), |d| {
                d.child(field("Work email (optional)", self.auth_input(&self.auth.sso_email)
                    .prefix(Icon::new(I::Mail).small()).tab_index(6)))
                    .child(help("Retry and Copy add this email to the sign-in URL.", cx))
            })
            .child(h_flex().gap_2().flex_wrap()
                .child(Button::new("reopen-browser").outline().icon(I::ExternalLink).label("Retry SSO")
                    .disabled(busy)
                    .on_click(cx.listener(|v,_,w,cx|v.retry_sso(BrowserLaunch::Open,w,cx))))
                .child(Button::new("copy-sso").outline().icon(I::Copy).label("Copy sign-in link")
                    .disabled(busy)
                    .on_click(cx.listener(|v,_,w,cx|v.retry_sso(BrowserLaunch::Copy,w,cx)))))
            .child(h_flex().flex_wrap().justify_between()
                .child(Button::new("sso-website").link().small().label("Choose SSO on website")
                    .tooltip("Open the server’s login page without an email hint")
                    .disabled(busy)
                    .on_click(cx.listener(|v,_,w,cx|v.retry_sso(BrowserLaunch::Website,w,cx))))
                .map(|d| if self.auth.site.as_ref().is_some_and(|site|site.password) {
                    d.child(self.page_link("Use password",Page::Password,cx))
                } else {
                    d.child(self.page_link("Use access token",Page::Token,cx))
                }))
    }

    fn provider_buttons(
        &self,
        providers: &[murmur_core::auth::Provider],
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let busy = self.signing_in();
        h_flex()
            .gap_1()
            .flex_wrap()
            .children(providers.iter().enumerate().map(|(index, provider)| {
                h_flex()
                    .gap_1()
                    .child(
                        Button::new(("provider", index))
                            .outline()
                            .icon(I::ExternalLink)
                            .label(provider.title.clone())
                            .tooltip(format!("Sign in with {}", provider.service))
                            .disabled(busy)
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.provider_login(index, BrowserLaunch::Open, w, cx);
                            })),
                    )
                    .child(
                        Button::new(("copy-provider", index))
                            .ghost()
                            .icon(I::Copy)
                            .tooltip(format!(
                                "Copy a {} sign-in link for another browser",
                                provider.service
                            ))
                            .disabled(busy)
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.provider_login(index, BrowserLaunch::Copy, w, cx);
                            })),
                    )
            }))
    }

    fn auth_footer(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let form = &self.auth;
        let register = form.site.as_ref().map_or(Signup::Disabled, |s| s.signup);
        let password = form.site.as_ref().is_none_or(|s| s.password);
        let busy = self.signing_in();
        v_flex()
            .gap_2()
            .when(form.page != Page::Password || password, |d| {
                d.child(
                    Button::new("sign-in")
                        .tab_index(5)
                        .primary()
                        .label(form.page.submit())
                        .w_full()
                        .h(px(38.))
                        .loading(busy)
                        .disabled(busy || form.waiting_for_http(cx))
                        .on_click(cx.listener(|v, _, w, cx| v.auth_submit(w, cx))),
                )
            })
            .when(
                form.page == Page::Password && form.legacy_http(cx).is_none(),
                |d| {
                    d.when_some(form.site.as_ref(), |d, site| {
                        d.when(!site.providers.is_empty(), |d| {
                            d.child(self.provider_buttons(&site.providers, cx))
                        })
                        .when(site.magic, |d| {
                            d.child(self.page_link(
                                "Sign in as a guest",
                                Page::Request(Topic::Guest),
                                cx,
                            ))
                        })
                    })
                    .child(
                        h_flex()
                            .flex_wrap()
                            .justify_between()
                            .gap_1()
                            .when(register != Signup::Disabled && form.bound.is_none(), |b| {
                                b.child(self.page_link(
                                    if register == Signup::Open {
                                        "Create account"
                                    } else {
                                        "Use an invitation"
                                    },
                                    Page::Create,
                                    cx,
                                ))
                            })
                            .child(self.page_link("Verify email", Page::Request(Topic::Email), cx)),
                    )
                },
            )
            .when(form.restored.is_some() && !busy, |d| {
                d.child(
                    Button::new("retry-session")
                        .disabled(form.waiting_for_http(cx))
                        .icon(I::RotateCcw)
                        .label(if form.paused() {
                            "Connect"
                        } else {
                            "Retry saved session"
                        })
                        .tooltip("Connect with the saved session (Ctrl+Alt+C)")
                        .on_click(cx.listener(|v, _, w, cx| v.retry_session(w, cx))),
                )
            })
            .child(self.sign_in_notice(cx))
            .when(form.page == Page::Browser && !busy, |d| {
                d.child(self.browser_options(cx))
            })
    }

    fn sign_in_notice(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let form = &self.auth;
        let busy = self.signing_in();
        let issue = form
            .issue
            .as_ref()
            .or(form.site_issue.as_ref())
            .filter(|e| !busy && (self.notice.is_empty() || self.notice == e.summary));
        div().map(|form| {
            if let Some(error) = issue.filter(|e| !e.details.is_empty()) {
                let report = format!("{}\n{}", error.summary, error.details);
                let (message, metadata) = error
                    .details
                    .split_once('\n')
                    .map_or((error.details.as_str(), None), |(message, info)| {
                        (message, Some(info))
                    });
                let accent = if error.summary == murmur_core::auth::MFA {
                    cx.theme().primary
                } else {
                    cx.theme().danger
                };
                form.child(
                    v_flex()
                        .w_full()
                        .min_w_0()
                        .gap_1()
                        .p_3()
                        .rounded_lg()
                        .bg(accent.opacity(0.07))
                        .border_1()
                        .border_color(accent.opacity(0.32))
                        .child(
                            h_flex()
                                .w_full()
                                .gap_2()
                                .child(Icon::new(I::Info).small().text_color(accent))
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(error.summary),
                                )
                                .child(
                                    Button::new("copy-signin-error")
                                        .ghost()
                                        .small()
                                        .icon(I::Copy)
                                        .tooltip("Copy sign-in error")
                                        .on_click(move |_, _, cx| {
                                            cx.write_to_clipboard(
                                                gpui_kit::ClipboardItem::new_string(report.clone()),
                                            );
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .id("signin-details")
                                .min_w_0()
                                .w_full()
                                .max_h(px(196.))
                                .overflow_y_scroll()
                                .text_sm()
                                .child(message.to_owned())
                                .when(error.summary == murmur_core::auth::MASKED_LOGIN, |d| {
                                    d.child(div().mt_1().child(
                                        "SSO may be optional. Try the same login you use on the website."
                                    ))
                                })
                                .when_some(metadata, |d, info| {
                                    d.child(
                                        div()
                                            .mt_1()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(info.replace(" · ", "\n")),
                                    )
                                }),
                        ),
                )
            } else {
                form.child(
                    div()
                        .min_h(px(42.))
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(issue.map_or(self.notice, |e| e.summary)),
                )
            }
        })
    }
    fn session_options(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let form = &self.auth;
        let cancel = self.commands.is_some() || form.automatic.is_some();
        let retry = form.bound.is_some() && form.page.main() && !self.signing_in();
        v_flex().gap_2()
            .when(cancel, |d|d.child(Button::new("cancel-login").ghost().label(if form.automatic.is_some() {format!("Retry in {}s · Cancel",form.backoff.interval().as_secs_f32())} else {"Cancel sign-in".to_owned()}).on_click(cx.listener(|v,_,w,cx|v.cancel_login(w,cx)))))
            .when(retry, |d| {
                if form.edit.is_some() {
                    d.child(Button::new("cancel-edit").ghost().label("Cancel edit").on_click(cx.listener(|v,_,w,cx|v.cancel_server_edit(w,cx))))
                }else if form.mode==Mode::ConfirmRemoval{
                    d.child(help("Forget this account on this device? Your drafts will stay encrypted for the next sign-in.",cx))
                    .child(h_flex().gap_2()
                        .child(Button::new("keep-login").label("Keep account").on_click(cx.listener(|v,_,_,cx|{v.auth.cancel_forget();cx.notify();})))
                        .child(Button::new("confirm-forget").danger().label("Forget account").on_click(cx.listener(|v,_,w,cx|v.forget_login(w,cx)))))
                }else {
                    d.child(h_flex().flex_wrap().justify_between()
                        .child(Button::new("new-account").ghost().small().icon(I::UserPlus).label("Add account").on_click(cx.listener(|_,_,_,cx|cx.emit(crate::AccountEvent::Add))))
                        .when(form.can_edit(),|d|d.child(Button::new("edit-login").ghost().small().label("Edit server").tooltip("Edit server (Ctrl+Alt+E)").on_click(cx.listener(|v,_,w,cx|v.edit_server(w,cx)))))
                        .child(Button::new("forget-login").ghost().small().label("Forget account").on_click(cx.listener(|v,_,w,cx|v.forget_login(w,cx)))))
                }
            })
    }
    pub fn sign_in(&self, w: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let narrow = crate::chrome::viewport(w).width < px(860.);
        let form = &self.auth;
        h_flex().size_full().relative()
            .when(!narrow,|d|d.child(cover()))
            .child(v_flex().id("auth-form").h_full().flex_1().min_w_0().overflow_y_scroll()
                .child(v_flex().w_full().min_h_full().items_center().justify_center().p_6().flex_shrink_0()
                    .child(v_flex().w(px(if form.page==Page::Browser {420.} else {370.})).max_w_full().gap_4()
                        .when(narrow,|d|d.child(brand()))
                        .child(self.access_header(cx))
                        .map(|d|match form.page{
                            Page::Password=>d.when(form.site.as_ref().is_none_or(|s|s.password),|d|d.child(self.password_fields(cx))),
                            Page::Token=>d.child(field("Personal access token",self.credential_input(&form.password,cx).aria_label("Access token")
                                .prefix(Icon::new(I::KeyRound).small()).mask_toggle().tab_index(2)))
                                .child(help("Use a token generated in your Mattermost account settings.",cx))
                                .child(field("Username or email (optional)",self.credential_input(&form.user,cx).tab_index(3)))
                                .child(help("Saved as a hint for password sign-in. Only the token is sent.",cx)),
                            Page::Create=>d.child(self.account_creation(cx)),
                            _=>d.child(self.recovery(cx)),
                        })
                        .child(self.auth_footer(cx))
                        .when(self.commands.is_some() || form.bound.is_some(), |d|d.child(self.session_options(cx))))))
            .when(form.mode!=Mode::Additional,|d|d.child(div().absolute().top_4().right_4().child(
                Button::new("auth-workspaces").ghost().icon(I::PanelsTopLeft).tooltip("Manage workspaces (Ctrl+Shift+L)")
                .on_click(cx.listener(|_,_,_,cx|cx.emit(crate::AccountEvent::Workspaces))))))
            .when(form.mode==Mode::Additional && !form.busy,|d|d.child(div().absolute().top_4().right_4().child(
                Button::new("close-login").ghost().icon(I::X).label("Close").on_click(cx.listener(|_,_,_,cx|cx.emit(crate::AccountEvent::Remove))))))
    }
}
