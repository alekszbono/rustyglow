//! How the window looks: panes of glass over rustyfiles' HyperGlass, lit by the colour that is chosen.

use glow_core::lights::Kind;
use glow_core::model::{Effect, MAX_BRIGHTNESS, MAX_SPEED, Rgb, Setting};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Sizable as _, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{App, Knob, Target};
use crate::hardware::RamSetup;
use crate::look::Look;
use crate::preview;

const LEDS: usize = 28;

const SWATCHES: [Rgb; 12] = [
    Rgb::new(255, 0, 0),
    Rgb::new(255, 72, 0),
    Rgb::new(255, 160, 0),
    Rgb::new(255, 255, 0),
    Rgb::new(120, 255, 0),
    Rgb::new(0, 255, 60),
    Rgb::new(0, 255, 200),
    Rgb::new(0, 140, 255),
    Rgb::new(0, 20, 255),
    Rgb::new(130, 0, 255),
    Rgb::new(255, 0, 160),
    Rgb::new(255, 255, 255),
];

fn paint(c: Rgb) -> Hsla {
    rgb((u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b)).into()
}

fn glow(c: Hsla, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow::new(px(0.), px(0.), c).blur_radius(px(blur)).spread_radius(px(spread))
}

/// A pane: brighter at the top where the light falls on it, with a fine bright edge.
fn pane(l: &Look) -> Div {
    let (top, bottom, edge) = if l.dark {
        (white().opacity(0.085), white().opacity(0.025), white().opacity(0.13))
    } else {
        (white().opacity(0.62), white().opacity(0.34), white().opacity(0.75))
    };
    div()
        .rounded(px(18.))
        .border_1()
        .border_color(edge)
        .bg(linear_gradient(180., linear_color_stop(top, 0.), linear_color_stop(bottom, 1.)))
        .shadow(vec![BoxShadow::new(px(0.), px(1.), white().opacity(if l.dark { 0.10 } else { 0.5 })).blur_radius(px(1.)).inset()])
}

fn caption(l: &Look, text: impl Into<SharedString>) -> Div {
    div().text_xs().text_color(l.text_secondary).child(text.into())
}

/// A capsule that can be chosen, by mouse or keyboard.
fn capsule(id: impl Into<ElementId>, l: &Look, chosen: bool, light: Hsla) -> Stateful<Div> {
    let (hover, pressed, ring) = (l.hover, l.pressed, l.accent.opacity(0.7));
    div()
        .id(id)
        .tab_index(0)
        .cursor_pointer()
        .rounded(px(12.))
        .border_1()
        .border_color(if chosen { light.opacity(0.65) } else { transparent_black() })
        .focus_visible(move |s| s.border_color(ring))
        .when(chosen, |d| {
            d.bg(linear_gradient(
                180.,
                linear_color_stop(light.opacity(0.30), 0.),
                linear_color_stop(light.opacity(0.12), 1.),
            ))
            .shadow(vec![glow(light.opacity(0.28), 14., 0.)])
        })
        .when(!chosen, |d| d.hover(move |s| s.bg(hover)).active(move |s| s.bg(pressed)))
}

impl App {
    fn ram_ready(&self) -> bool {
        self.state.ram_on && self.ram_setup == RamSetup::Ready
    }

    /// A look as this hardware shows it: some effects bring their own colours.
    fn shown(&self, s: Setting) -> Setting {
        Setting { rainbow: s.rainbow || self.own_colors(s.effect), ..s }
    }

    /// The colour the window itself is lit with.
    fn light(&self, s: &Setting) -> Hsla {
        let c = match s.effect {
            Effect::Off => return self.look.text_secondary.opacity(0.6),
            _ if s.uses_rainbow() => return self.look.accent,
            _ => s.used_colors()[0],
        };
        // near-black gives no light to see by
        if c.r.max(c.g).max(c.b) < 60 { self.look.text_secondary } else { paint(c) }
    }

    fn device(&self, t: Target, name: String, note: String, cx: &Context<Self>) -> impl IntoElement {
        let l = &self.look;
        let s = self.setting_of(t);
        let unlit = t == Target::Ram && !self.ram_ready();
        let light = if unlit { l.text_secondary.opacity(0.6) } else { self.light(&s) };
        capsule(SharedString::from(format!("device-{name}")), l, self.target == t, light)
            .w_full()
            .px_3()
            .py_2()
            .flex()
            .items_center()
            .gap_3()
            .child(div().size(px(9.)).flex_none().rounded_full().bg(light).shadow(vec![glow(light.opacity(0.8), 8., 1.)]))
            .child(
                v_flex()
                    .min_w_0()
                    .child(div().text_sm().whitespace_nowrap().child(name))
                    .when(!note.is_empty(), |d| d.child(caption(l, note).truncate())),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.choose(t, window, cx)))
    }

    fn devices(&self, cx: &Context<Self>) -> impl IntoElement {
        let t = self.lang;
        let mut list: Vec<AnyElement> = Vec::new();
        if let Some(lights) = self.lights.as_ref().filter(|l| !l.is_empty()) {
            let mut all = if self.model.is_empty() { t.t("Motherboard", "Alaplap").to_owned() } else { self.model.clone() };
            if self.state.ram_on {
                all.push_str(" + RAM");
            }
            list.push(self.device(Target::All, t.t("Everything", "Összes").into(), all, cx).into_any_element());
            for (id, light) in lights.iter() {
                let note = match light.kind {
                    Kind::Rgb => t.t("12 V strip", "12 V szalag"),
                    Kind::Fan => t.t("Fans, JAF", "Ventilátorok, JAF"),
                    Kind::Board => t.t("On the board", "Az alaplapon"),
                    Kind::Argb => t.t("5 V addressable", "5 V címezhető"),
                };
                list.push(self.device(Target::Light(id), light.name.clone(), note.into(), cx).into_any_element());
            }
        }
        list.push(self.device(Target::Ram, t.t("Memory", "RAM").into(), "ENE DDR4 / DDR5".into(), cx).into_any_element());
        if !self.lamps.is_empty() {
            list.push(self.device(Target::Windows, "Windows".into(), "Dynamic Lighting".into(), cx).into_any_element());
        }
        let restore = Switch::new("restore")
            .small()
            .checked(self.state.restore)
            .label(t.t("Restore at sign-in", "Betöltés belépéskor"))
            .tooltip(t.t(
                "Only for hardware that forgets its look without power. Runs once and exits.",
                "Csak akkor kell, ha a hardver áram nélkül elfelejti a színt. Egyszer lefut, majd kilép.",
            ))
            .on_click(cx.listener(|this, on: &bool, _, cx| this.set_restore(*on, cx)));
        v_flex()
            .w(px(228.))
            .flex_none()
            .h_full()
            .gap_2()
            .child(
                pane(&self.look)
                    .id("devices")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(list),
            )
            .child(pane(&self.look).p_3().child(restore))
    }

    fn strip(&self, s: &Setting) -> impl IntoElement {
        let t = self.born.elapsed().as_secs_f32();
        let light = self.light(s);
        let name = match self.target {
            Target::All => self.lang.t("Everything", "Összes").to_string(),
            Target::Light(id) => self.lights.as_ref().and_then(|l| l.get(id)).map(|l| l.name.clone()).unwrap_or_default(),
            Target::Ram => self.lang.t("Memory", "RAM").into(),
            Target::Windows => self.lamps.join(", "),
        };
        let off = if self.look.dark { white().opacity(0.07) } else { black().opacity(0.08) };
        pane(&self.look)
            .flex_none()
            .px_5()
            .py_4()
            .shadow(vec![glow(light.opacity(if s.effect == Effect::Off { 0. } else { 0.20 }), 42., 0.)])
            .child(
                h_flex()
                    .justify_between()
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(caption(&self.look, self.lang.effect(s.effect))),
            )
            .child(h_flex().mt_4().mb_1().justify_between().children((0..LEDS).map(|i| {
                let c = preview::led(s, i, LEDS, t);
                let level = f32::from(c.r.max(c.g).max(c.b)) / 255.;
                let c = paint(c);
                div()
                    .size(px(13.))
                    .rounded_full()
                    .bg(off)
                    .child(div().size_full().rounded_full().bg(c.opacity(level.min(1.))))
                    .when(level > 0.04, |d| d.shadow(vec![glow(c.opacity(0.75 * level), 14., 2.)]))
            })))
    }

    fn effects_pane(&self, s: &Setting, cx: &Context<Self>) -> impl IntoElement {
        let l = &self.look;
        let t = self.born.elapsed().as_secs_f32();
        let light = self.light(s);
        let pills = self.effects().into_iter().map(|e| {
            let chosen = s.effect == e;
            // a still from the middle of each effect; only the chosen one moves
            let sample = self.shown(Setting { effect: e, brightness: MAX_BRIGHTNESS, speed: 1, ..s.clone() });
            let at = if chosen { t } else { 0.9 };
            capsule(SharedString::from(format!("effect-{e:?}")), l, chosen, light)
                .w(px(148.))
                .flex_grow(1.)
                .px_3()
                .py_2()
                .child(div().text_sm().child(self.lang.effect(e)))
                .child(h_flex().mt_1p5().gap_1().children((0..7).map(|i| {
                    let c = preview::led(&sample, i, 7, at);
                    let level = f32::from(c.r.max(c.g).max(c.b)) / 255.;
                    div().h(px(4.)).flex_1().rounded_full().bg(l.border).child(div().size_full().rounded_full().bg(paint(c).opacity(level)))
                })))
                .on_click(cx.listener(move |this, _, window, cx| this.edit(window, cx, |s| s.effect = e)))
        });
        pane(l).flex_none().p_3().child(h_flex().flex_wrap().gap_2().children(pills))
    }

    /// A track with a round handle; the colours along it are what the handle picks.
    fn track(&self, knob: Knob, at: f32, cx: &Context<Self>) -> impl IntoElement {
        let (h, s, _) = self.hsv;
        let bounds = self.tracks[knob as usize].clone();
        let stops: Vec<Rgb> = match knob {
            Knob::Hue => (0..=6).map(|i| preview::hsv(i as f32 * 60., 1., 1.)).collect(),
            Knob::Saturation => vec![Rgb::new(255, 255, 255), preview::hsv(h, 1., 1.)],
        };
        let n = stops.len() - 1;
        let handle = match knob {
            Knob::Hue => preview::hsv(h, 1., 1.),
            Knob::Saturation => preview::hsv(h, s, 1.),
        };
        let ring = self.look.accent.opacity(0.7);
        div()
            .id(("track", knob as usize))
            .relative()
            .h(px(22.))
            .w_full()
            .tab_index(0)
            .cursor_pointer()
            .rounded_full()
            .border_1()
            .border_color(white().opacity(0.25))
            .focus_visible(move |s| s.border_color(ring))
            .child(canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {}).absolute().size_full())
            .child(h_flex().size_full().rounded_full().overflow_hidden().children((0..n).map(|i| {
                div()
                    .h_full()
                    .flex_1()
                    .when(i == 0, |d| d.rounded_l_full())
                    .when(i == n - 1, |d| d.rounded_r_full())
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(paint(stops[i]), 0.),
                        linear_color_stop(paint(stops[i + 1]), 1.),
                    ))
            })))
            .child(
                div()
                    .absolute()
                    .top(px(-3.))
                    .left(relative(at.clamp(0., 1.)))
                    .ml(px(-13.))
                    .size(px(26.))
                    .rounded_full()
                    .border_3()
                    .border_color(white())
                    .bg(paint(handle))
                    .shadow(vec![BoxShadow::new(px(0.), px(2.), black().opacity(0.4)).blur_radius(px(6.))]),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.drag = Some(knob);
                    this.drag_to(e.position.x, window, cx);
                }),
            )
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, window, cx| {
                let step = match e.keystroke.key.as_str() {
                    "left" | "down" => -0.01,
                    "right" | "up" => 0.01,
                    _ => return,
                };
                cx.stop_propagation();
                this.turn(knob, at + step, window, cx);
            }))
    }

    fn colors_pane(&self, s: &Setting, cx: &Context<Self>) -> impl IntoElement {
        let (l, t) = (&self.look, self.lang);
        let own = !s.uses_rainbow();
        let takes = self.colors(s.effect);
        let slots = s.colors.iter().take(takes.max(1)).enumerate().map(|(i, c)| {
            let (c, chosen, edge) = (paint(*c), i == self.slot, l.text);
            div()
                .id(("slot", i))
                .tab_index(0)
                .size(px(34.))
                .rounded_full()
                .cursor_pointer()
                .border_2()
                .border_color(if chosen { edge } else { white().opacity(0.25) })
                .focus_visible(move |s| s.border_color(edge))
                .bg(c)
                .when(chosen, |d| d.shadow(vec![glow(c.opacity(0.7), 14., 1.)]))
                .on_click(cx.listener(move |this, _, window, cx| this.choose_slot(i, window, cx)))
        });
        let swatches = SWATCHES.into_iter().enumerate().map(|(i, c)| {
            let edge = l.text;
            div()
                .id(("swatch", i))
                .tab_index(0)
                .size(px(20.))
                .rounded_full()
                .cursor_pointer()
                .border_1()
                .border_color(white().opacity(0.3))
                .hover(move |s| s.border_color(edge))
                .focus_visible(move |s| s.border_color(edge))
                .bg(paint(c))
                .on_click(cx.listener(move |this, _, window, cx| this.pick(c, window, cx)))
        });
        let rainbow = s.effect.moves() && self.target != Target::Windows && !self.own_colors(s.effect);
        pane(l)
            .flex_1()
            .min_w(px(330.))
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                h_flex()
                    .h(px(34.))
                    .gap_2()
                    .when(own, |d| d.children(slots))
                    .when(own && takes > s.colors.len(), |d| {
                        d.child(
                            Button::new("add")
                                .ghost()
                                .label("+")
                                .tooltip(t.t("Add a colour", "Szín hozzáadása"))
                                .on_click(cx.listener(|this, _, window, cx| this.add_color(window, cx))),
                        )
                    })
                    .when(own && takes > 1 && s.colors.len() > 1, |d| {
                        d.child(
                            Button::new("remove")
                                .ghost()
                                .label("−")
                                .tooltip(t.t("Remove this colour", "Szín törlése"))
                                .on_click(cx.listener(|this, _, window, cx| this.remove_color(window, cx))),
                        )
                    })
                    .child(div().flex_1())
                    .when(rainbow, |d| {
                        d.child(
                            Switch::new("rainbow")
                                .small()
                                .checked(s.rainbow)
                                .label(t.t("Rainbow", "Szivárvány"))
                                .on_click(cx.listener(|this, on: &bool, window, cx| {
                                    let on = *on;
                                    this.edit(window, cx, |s| s.rainbow = on)
                                })),
                        )
                    }),
            )
            .when(own, |d| {
                d.child(self.track(Knob::Hue, self.hsv.0 / 360., cx))
                    .child(self.track(Knob::Saturation, self.hsv.1, cx))
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .children(swatches)
                            .child(div().flex_1())
                            .child(div().w(px(88.)).child(Input::new(&self.hex).small())),
                    )
            })
            .when(!own, |d| {
                d.child(caption(l, t.t("The controller's own rainbow colours.", "A vezérlő saját szivárványszínei.")))
            })
    }

    fn level(
        &self,
        id: &'static str,
        name: &'static str,
        steps: std::ops::RangeInclusive<u8>,
        value: u8,
        set: fn(&mut Setting, u8),
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let l = &self.look;
        let (accent, off, ring) = (l.accent, l.selection, l.text);
        v_flex().gap_1p5().child(caption(l, name)).child(h_flex().gap_1().children(steps.map(|n| {
            let on = n <= value;
            div()
                .id((id, usize::from(n)))
                .tab_index(0)
                .flex_1()
                .h(px(16.))
                .rounded_full()
                .cursor_pointer()
                .border_1()
                .border_color(white().opacity(0.12))
                .focus_visible(move |s| s.border_color(ring))
                .bg(if on { accent } else { off })
                .when(!on, |d| d.hover(move |s| s.bg(accent.opacity(0.35))))
                .on_click(cx.listener(move |this, _, window, cx| this.edit(window, cx, |s| set(s, n))))
        })))
    }

    fn tuning_pane(&self, s: &Setting, cx: &Context<Self>) -> impl IntoElement {
        let t = self.lang;
        let light = match (self.target, &self.lights) {
            (Target::Light(id), Some(l)) => l.get(id).map(|l| (id, l.leds)),
            _ => None,
        };
        pane(&self.look)
            .w(px(230.))
            .flex_none()
            .p_4()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.level("bright", t.t("Brightness", "Fényerő"), 1..=MAX_BRIGHTNESS, s.brightness, |s, n| s.brightness = n, cx))
            .when(s.effect.moves() && self.has_speed(), |d| {
                d.child(self.level("speed", t.t("Speed", "Sebesség"), 0..=MAX_SPEED, s.speed, |s, n| s.speed = n, cx))
            })
            .when_some(light, |d, (id, leds)| {
                let step = |name: &'static str, leds: u8, by: i32| {
                    Button::new(name)
                        .ghost()
                        .small()
                        .label(if by > 0 { format!("+{by}") } else { format!("−{}", -by) })
                        .on_click(cx.listener(move |this, _, window, cx| this.set_leds(id, i32::from(leds) + by, window, cx)))
                };
                d.when_some(leds, |d, n| {
                    d.child(v_flex().gap_1().child(caption(&self.look, t.t("LEDs on this header", "LED-ek ezen a csatlakozón"))).child(
                        h_flex()
                            .justify_between()
                            .child(step("less10", n, -10))
                            .child(step("less", n, -1))
                            .child(div().text_sm().child(n.to_string()))
                            .child(step("more", n, 1))
                            .child(step("more10", n, 10)),
                    ))
                })
                .child(
                    Button::new("blink")
                        .outline()
                        .small()
                        .disabled(self.busy)
                        .label(t.t("Blink to find it", "Villogtatás"))
                        .on_click(cx.listener(move |this, _, window, cx| this.blink(id, window, cx))),
                )
            })
    }

    fn ram_pane(&self, cx: &Context<Self>) -> impl IntoElement {
        let (l, t) = (&self.look, self.lang);
        let sticks = self.ram_info.sticks.iter().enumerate().map(|(i, s)| {
            caption(l, format!("{} {} · {} LED · {} · 0x{:02X}", t.t("Module", "Modul"), i + 1, s.leds, s.firmware, s.address))
        });
        let ready = self.ram_ready();
        pane(l)
            .flex_none()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .when(!ready, |d| {
                d.child(div().text_sm().child(t.t(
                    "Memory lighting needs a driver. rustyglow brings PawnIO 2.2.0 with it: signed, open source. \
                     Windows asks for permission once.",
                    "A RAM világításához driver kell. A rustyglow magával hozza a PawnIO 2.2.0-t: aláírt, nyílt forrású. \
                     A Windows egyszer kér engedélyt.",
                )))
                .child(caption(l, t.t(
                    "FACEIT refused PawnIO before 2.1. The current one is reported to pass, but FACEIT can change its list.",
                    "A FACEIT a 2.1 előtti PawnIO-t tiltotta. A mostani a visszajelzések szerint átmegy, de a FACEIT listája változhat.",
                )))
                .child(
                    Button::new("install")
                        .primary()
                        .disabled(self.busy)
                        .label(match self.ram_setup {
                            RamSetup::Outdated => t.t("Update the memory helper", "RAM segédprogram frissítése"),
                            _ => t.t("Turn memory lighting on", "RAM világítás bekapcsolása"),
                        })
                        .on_click(cx.listener(|this, _, window, cx| this.install_ram(window, cx))),
                )
            })
            .when(ready, |d| {
                d.children(sticks)
                    .when_some(self.ram_info.error.as_ref(), |d, e| {
                        d.child(div().text_sm().text_color(l.danger).child(t.ram(e)))
                    })
                    .child(
                        h_flex()
                            .justify_between()
                            .child(caption(l, t.t("Memory changes when you save.", "A RAM mentéskor változik.")))
                            .child(
                                Button::new("remove-ram")
                                    .ghost()
                                    .small()
                                    .disabled(self.busy)
                                    .label(t.t("Remove the driver", "Driver eltávolítása"))
                                    .on_click(cx.listener(|this, _, window, cx| this.remove_ram(window, cx))),
                            ),
                    )
            })
    }

    /// The first start's notice: what will be installed, before anything is.
    fn question(&self, cx: &Context<Self>) -> impl IntoElement {
        let (l, t) = (&self.look, self.lang);
        let card = pane(l)
            .w(px(520.))
            .p_6()
            .bg(if l.dark { rgb(0x22252B) } else { rgb(0xF7F8FA) })
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(t.t(
                "rustyglow will install the PawnIO driver",
                "A rustyglow telepíti a PawnIO drivert",
            )))
            .child(div().text_sm().child(t.t(
                "The lights on memory modules can only be reached through a kernel driver. rustyglow brings PawnIO 2.2.0 for \
                 this: a trustworthy, signed, open-source driver that only runs modules signed by its author.",
                "A RAM modulok fényeit csak kernel driveren át lehet elérni. A rustyglow ehhez a PawnIO 2.2.0-t hozza: \
                 megbízható, aláírt, nyílt forrású driver, és csak a készítője által aláírt modulokat futtat.",
            )))
            .child(div().text_sm().child(t.t(
                "Windows will ask for permission. The motherboard's lights work without the driver, and you can remove it \
                 any time on the Memory page.",
                "A Windows engedélyt fog kérni. Az alaplap fényei a driver nélkül is működnek, és a RAM oldalon bármikor \
                 eltávolíthatod.",
            )))
            .child(caption(l, t.t(
                "Anti-cheats keep their own driver lists. FACEIT refused PawnIO before 2.1; the current one is reported to pass.",
                "Az anti-cheatek saját driverlistát vezetnek. A FACEIT a 2.1 előtti PawnIO-t tiltotta; a mostani a \
                 visszajelzések szerint átmegy.",
            )))
            .child(
                h_flex()
                    .mt_2()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("skip-driver")
                            .ghost()
                            .label(t.t("Skip memory lighting", "RAM világítás nélkül"))
                            .on_click(cx.listener(|this, _, window, cx| this.answer(false, window, cx))),
                    )
                    .child(
                        Button::new("install-driver")
                            .primary()
                            .label(t.t("Install PawnIO", "PawnIO telepítése"))
                            .on_click(cx.listener(|this, _, window, cx| this.answer(true, window, cx))),
                    ),
            );
        div()
            .absolute()
            .top(px(36.))
            .left_0()
            .right_0()
            .bottom_0()
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .bg(black().opacity(0.45))
            .child(card)
    }

    fn banner(&self, bad: bool, text: String) -> Div {
        let l = &self.look;
        let c = if bad { l.danger } else { rgb(if l.dark { 0x6CCB5F } else { 0x0F7B0F }).into() };
        h_flex()
            .flex_none()
            .gap_3()
            .px_4()
            .py_2()
            .rounded(px(12.))
            .border_1()
            .border_color(c.opacity(0.5))
            .bg(c.opacity(0.14))
            .child(div().flex_1().min_w_0().text_sm().child(text))
    }

    fn footer(&self, cx: &Context<Self>) -> impl IntoElement {
        let t = self.lang;
        let changed = self.changed();
        h_flex()
            .flex_none()
            .gap_2()
            .child(
                Button::new("language")
                    .ghost()
                    .small()
                    .label(t.t("Magyar", "English"))
                    .on_click(cx.listener(|this, _, _, cx| this.switch_language(cx))),
            )
            .child(caption(
                &self.look,
                if changed { t.t("Shown, not saved yet", "Látszik, de még nincs mentve") } else { "" },
            ))
            .child(div().flex_1())
            .child(
                Button::new("revert")
                    .ghost()
                    .disabled(!changed || self.busy)
                    .label(t.t("Undo", "Visszavonás"))
                    .on_click(cx.listener(|this, _, window, cx| this.revert(window, cx))),
            )
            .child(
                Button::new("save")
                    .primary()
                    .disabled(!changed || self.busy)
                    .label(t.t("Save to hardware", "Mentés a hardverbe"))
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
    }
}

impl Render for App {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = self.look.clone();
        let t = self.lang;
        let s = self.shown(self.setting());
        let usable = match self.target {
            Target::Ram => self.ram_ready(),
            Target::Windows => true,
            _ => self.lights.is_some(),
        };
        let other = self.other.map(|name| {
            let text = t.t("is running and can overwrite these colours.", "fut, és felülírhatja ezeket a színeket.");
            self.banner(true, format!("{name} {text}")).when(name == "Mystic Light", |d| {
                d.child(
                    Button::new("stop-mystic")
                        .outline()
                        .small()
                        .disabled(self.busy)
                        .label(t.t("Stop it", "Leállítás"))
                        .on_click(cx.listener(|this, _, window, cx| this.stop_mystic(window, cx))),
                )
            })
        });
        let report = |cx: &Context<Self>| {
            Button::new("report")
                .outline()
                .small()
                .label(t.t("Copy details", "Adatok másolása"))
                .on_click(cx.listener(|this, _, window, cx| this.copy_report(window, cx)))
        };
        let untried = self.untried().map(|name| {
            let text = t.t(
                "support is new and was not tried on every board. If something is wrong, copy the details into a GitHub issue.",
                "támogatása új, nem minden lapon kipróbált. Ha valami nem jó, másold az adatokat egy GitHub hibajegybe.",
            );
            self.banner(false, format!("{name}: {text}")).child(report(cx))
        });
        let content = v_flex()
            .id("content")
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_3()
            .child(
                v_flex()
                    .id("controls")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap_3()
                    .children(other)
                    .children(untried)
                    .when_some(self.board_error, |d, e| d.child(self.banner(true, t.hid(e).into()).child(report(cx))))
                    .when_some(self.notice.as_ref(), |d, n| d.child(self.banner(n.bad, n.text.clone())))
                    .when(usable, |d| d.child(self.strip(&s)))
                    .when(self.target == Target::Ram, |d| d.child(self.ram_pane(cx)))
                    .when(usable, |d| {
                        d.child(self.effects_pane(&s, cx)).when(s.effect != Effect::Off, |d| {
                            d.child(
                                h_flex().items_stretch().gap_3().child(self.colors_pane(&s, cx)).child(self.tuning_pane(&s, cx)),
                            )
                        })
                    }),
            )
            .child(self.footer(cx));
        v_flex()
            .relative()
            .size_full()
            .bg(l.window)
            .text_color(l.text)
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                if this.drag.is_some() {
                    if e.pressed_button == Some(MouseButton::Left) {
                        this.drag_to(e.position.x, window, cx);
                    } else {
                        this.drag = None;
                    }
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.drag = None))
            .child(TitleBar::new().child(div().text_sm().text_color(l.text_secondary).child(crate::NAME)))
            .child(h_flex().items_stretch().flex_1().min_h_0().px_4().pb_4().pt_1().gap_3().child(self.devices(cx)).child(content))
            .when(self.asking, |d| d.child(self.question(cx)))
    }
}
