//! How the window looks: panes of glass over rustyfiles' HyperGlass, lit by the colour that is chosen.

use glow_core::lights::Kind;
use glow_core::live::{self, Motion};
use glow_core::matching::Match;
use glow_core::model::{Effect, MAX_BRIGHTNESS, MAX_SPEED, Rgb, Setting};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Icon, IconName, Sizable as _, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use glow_core::preview;
use glow_core::sound::Sound;

use crate::app::{App, Knob, Tab, Target};
use crate::hardware::RamSetup;
use crate::look::{self, Look, solid as paint};

const LEDS: usize = 28;

pub const SWATCHES: [Rgb; 12] = [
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

pub fn glow(c: Hsla, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow::new(px(0.), px(0.), c).blur_radius(px(blur)).spread_radius(px(spread))
}

/// A pane: brighter at the top where the light falls on it, with a fine bright edge.
pub fn pane(l: &Look) -> Div {
    let (top, bottom, edge) = if l.dark {
        (white().opacity(0.085), white().opacity(0.025), white().opacity(0.13))
    } else {
        (white().opacity(0.62), white().opacity(0.34), white().opacity(0.75))
    };
    div()
        .rounded(px(l.round))
        .border_1()
        .border_color(edge)
        .bg(linear_gradient(180., linear_color_stop(top, 0.), linear_color_stop(bottom, 1.)))
        .shadow(vec![BoxShadow::new(px(0.), px(1.), white().opacity(if l.dark { 0.10 } else { 0.5 })).blur_radius(px(1.)).inset()])
}

pub fn caption(l: &Look, text: impl Into<SharedString>) -> Div {
    div().text_xs().text_color(l.text_secondary).child(text.into())
}

/// A capsule that can be chosen, by mouse or keyboard.
pub fn capsule(id: impl Into<ElementId>, l: &Look, chosen: bool, light: Hsla) -> Stateful<Div> {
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
    pub fn shown(&self, s: Setting) -> Setting {
        Setting { rainbow: s.rainbow || self.own_colors(s.effect), ..s }
    }

    /// LED `i` of `n` in a preview.
    pub fn led(&self, look: &Setting, motion: Option<&Motion>, i: usize, n: usize, t: f32, sound: &Sound) -> Rgb {
        match motion {
            Some(m) => live::led(look, m, i, n, t, sound),
            None => preview::led(look, i, n, t),
        }
    }

    /// The colour the window itself is lit with.
    pub fn light(&self, s: &Setting) -> Hsla {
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
        capsule(SharedString::from(format!("device-{name}")), l, self.target == t && !self.settings, light)
            .w_full()
            .px_3()
            .map(|d| if l.compact { d.py_1() } else { d.py_2() })
            .flex()
            .items_center()
            .gap_3()
            .child(div().size(px(9.)).flex_none().rounded_full().bg(light).shadow(vec![glow(light.opacity(0.8), 8., 1.)]))
            .child(
                v_flex()
                    .min_w_0()
                    .child(div().text_sm().whitespace_nowrap().child(name))
                    .when(!note.is_empty() && !l.compact, |d| d.child(caption(l, note).truncate())),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.choose(t, window, cx)))
    }

    fn devices(&self, cx: &Context<Self>) -> impl IntoElement {
        let t = self.lang;
        let mut list: Vec<AnyElement> = Vec::new();
        if let Some(lights) = self.lights.as_ref().filter(|l| !l.is_empty()) {
            let mut all = if self.model.is_empty() { t.t("Motherboard", "Alaplap", "Anakart", "메인보드").to_owned() } else { self.model.clone() };
            if self.state.ram_on {
                all.push_str(" + RAM");
            }
            list.push(self.device(Target::All, t.t("Everything", "Összes", "Tümü", "모두").into(), all, cx).into_any_element());
            for (id, light) in lights.iter() {
                let note = match light.kind {
                    Kind::Rgb => t.t("12 V strip", "12 V szalag", "12 V şerit", "12V 스트립"),
                    Kind::Fan => t.t("Fans, JAF", "Ventilátorok, JAF", "Fanlar, JAF", "팬, JAF"),
                    Kind::Board => t.t("On the board", "Az alaplapon", "Kartın üzerinde", "보드 내장"),
                    Kind::Argb => t.t("5 V addressable", "5 V címezhető", "5 V adreslenebilir", "5V 주소 지정 조명"),
                };
                list.push(self.device(Target::Light(id), light.name.clone(), note.into(), cx).into_any_element());
            }
        }
        list.push(self.device(Target::Ram, t.t("Memory", "RAM", "Bellek", "메모리").into(), "ENE DDR4 / DDR5".into(), cx).into_any_element());
        if !self.lamps.is_empty() {
            list.push(self.device(Target::Windows, "Windows".into(), t.t("Dynamic Lighting", "Dynamic Lighting", "Dynamic Lighting", "동적 조명").into(), cx).into_any_element());
        }
        let settings = capsule("settings", &self.look, self.settings, self.look.accent)
            .px_3()
            .py_2()
            .flex()
            .items_center()
            .gap_3()
            .child(Icon::new(IconName::Settings).small())
            .child(div().text_sm().child(t.t("Settings", "Beállítások", "Ayarlar", "설정")))
            .on_click(cx.listener(|this, _, window, cx| {
                this.tune(None, window, cx);
                this.settings = !this.settings;
                cx.notify();
            }));
        let lights = pane(&self.look).id("devices").flex_1().min_h_0().overflow_y_scroll().p_2().flex().flex_col().gap_1().children(list);
        let panel = self.state.panel.on.then(|| self.panel(cx).into_any_element());
        let (above, below) = if self.state.panel.below { (None, panel) } else { (panel, None) };
        v_flex()
            .w(px(if self.look.compact { 204. } else { 236. }))
            .flex_none()
            .h_full()
            .gap_2()
            .children(above)
            .child(lights)
            .children(below)
            .child(pane(&self.look).flex_none().p_1().child(settings))
    }

    fn strip(&self, s: &Setting) -> impl IntoElement {
        let t = self.born.elapsed().as_secs_f32();
        let light = self.light(s);
        let motion = self.motion();
        let id = if self.target == Target::Custom { self.selected } else { None };
        let sound = self.sound_for(id, t);
        let effect = motion.map_or_else(|| self.lang.effect(s.effect), |m| self.lang.show(m.show));
        let name = match self.target {
            Target::Custom => self.preset().map(|p| self.name_of(p)).unwrap_or_default(),
            Target::All => self.lang.t("Everything", "Összes", "Tümü", "모두").to_string(),
            Target::Light(id) => self.lights.as_ref().and_then(|l| l.get(id)).map(|l| l.name.clone()).unwrap_or_default(),
            Target::Ram => self.lang.t("Memory", "RAM", "Bellek", "메모리").into(),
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
                    .child(caption(&self.look, effect)),
            )
            .child(h_flex().mt_4().mb_1().justify_between().children((0..LEDS).map(|i| {
                let c = self.led(s, motion, i, LEDS, t, &sound);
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
    pub fn track(&self, knob: Knob, at: f32, cx: &Context<Self>) -> impl IntoElement {
        let (h, s, _) = self.hsv;
        let bounds = self.tracks.borrow_mut().entry(knob).or_default().clone();
        let (accent, plain) = (look::plain_rgb(self.look.accent), Rgb::new(110, 110, 110));
        let stops: Vec<Rgb> = match knob {
            Knob::Hue => (0..=6).map(|i| preview::hsv(i as f32 * 60., 1., 1.)).collect(),
            Knob::Saturation => vec![Rgb::new(255, 255, 255), preview::hsv(h, 1., 1.)],
            Knob::Glass(_) => vec![plain, accent],
            Knob::Tune(i) => vec![Rgb::default(), Match::PATCHES[i]],
        };
        let n = stops.len() - 1;
        let handle = match knob {
            Knob::Hue => preview::hsv(h, 1., 1.),
            Knob::Saturation => preview::hsv(h, s, 1.),
            Knob::Glass(_) => preview::mix(plain, accent, at.clamp(0., 1.)),
            Knob::Tune(i) => preview::scale(Match::PATCHES[i], at),
        };
        let id = match knob {
            Knob::Hue => 0,
            Knob::Saturation => 1,
            Knob::Glass(i) => 2 + i,
            Knob::Tune(i) => 7 + i,
        };
        let ring = self.look.accent.opacity(0.7);
        div()
            .id(("track", id))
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
                                .tooltip(t.t("Add a colour", "Szín hozzáadása", "Renk ekle", "색 추가"))
                                .on_click(cx.listener(|this, _, window, cx| this.add_color(window, cx))),
                        )
                    })
                    .when(own && takes > 1 && s.colors.len() > 1, |d| {
                        d.child(
                            Button::new("remove")
                                .ghost()
                                .label("−")
                                .tooltip(t.t("Remove this colour", "Szín törlése", "Bu rengi kaldır", "이 색 제거"))
                                .on_click(cx.listener(|this, _, window, cx| this.remove_color(window, cx))),
                        )
                    })
                    .child(div().flex_1())
                    .when(rainbow, |d| {
                        d.child(
                            Switch::new("rainbow")
                                .small()
                                .checked(s.rainbow)
                                .label(t.t("Rainbow", "Szivárvány", "Gökkuşağı", "무지개"))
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
                d.child(caption(l, t.t("The controller's own rainbow colours.", "A vezérlő saját szivárványszínei.", "Denetleyicinin kendi gökkuşağı renkleri.", "컨트롤러 자체의 무지개색입니다.")))
            })
    }

    pub fn level(
        &self,
        id: &'static str,
        name: &'static str,
        steps: std::ops::RangeInclusive<u8>,
        value: u8,
        set: impl Fn(&mut App, u8, &mut Window, &mut Context<App>) + Copy + 'static,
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
                .on_click(cx.listener(move |this, _, window, cx| set(this, n, window, cx)))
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
            .child(self.level("bright", t.t("Brightness", "Fényerő", "Parlaklık", "밝기"), 1..=MAX_BRIGHTNESS, s.brightness, |this, n, window, cx| this.edit(window, cx, |s| s.brightness = n), cx))
            .when(s.effect.moves() && self.has_speed(), |d| {
                d.child(self.level("speed", t.t("Speed", "Sebesség", "Hız", "속도"), 0..=MAX_SPEED, s.speed, |this, n, window, cx| this.edit(window, cx, |s| s.speed = n), cx))
            })
            .when_some(self.motion().cloned(), |d, m| d.child(self.motion_controls(&m, cx)))
            .when_some(light, |d, (id, leds)| {
                let step = |name: &'static str, leds: u8, by: i32| {
                    Button::new(name)
                        .ghost()
                        .small()
                        .label(if by > 0 { format!("+{by}") } else { format!("−{}", -by) })
                        .on_click(cx.listener(move |this, _, window, cx| this.set_leds(id, i32::from(leds) + by, window, cx)))
                };
                d.when_some(leds, |d, n| {
                    d.child(v_flex().gap_1().child(caption(&self.look, t.t("LEDs on this header", "LED-ek ezen a csatlakozón", "Bu bağlantıdaki LED sayısı", "이 헤더의 LED 수"))).child(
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
                        .label(t.t("Blink to find it", "Villogtatás", "Bulmak için yanıp söndür", "깜빡여 위치 찾기"))
                        .on_click(cx.listener(move |this, _, window, cx| this.blink(id, window, cx))),
                )
            })
    }

    fn ram_pane(&self, cx: &Context<Self>) -> impl IntoElement {
        let (l, t) = (&self.look, self.lang);
        let sticks = self.ram_info.sticks.iter().enumerate().map(|(i, s)| {
            caption(l, format!("{} {} · {} LED · {} · 0x{:02X}", t.t("Module", "Modul", "Modül", "모듈"), i + 1, s.leds, s.firmware, s.address))
        });
        let ready = self.ram_ready();
        pane(l)
            .flex_none()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .when(!ready, |d| {
                d.child(div().text_sm().child(t.t("Memory lighting needs a driver. rustyglow brings PawnIO 2.2.0 with it: signed, open source. Windows asks for permission once.", "A RAM világításához driver kell. A rustyglow magával hozza a PawnIO 2.2.0-t: aláírt, nyílt forrású. A Windows egyszer kér engedélyt.", "Bellek ışıkları bir sürücü gerektirir. rustyglow PawnIO 2.2.0 ile gelir: imzalı, açık kaynak. Windows bir kez izin ister.", "메모리 조명에는 드라이버가 필요합니다. rustyglow에 서명된 오픈 소스 PawnIO 2.2.0이 포함되어 있습니다. Windows에서 한 번 권한을 요청합니다.")))
                .child(caption(l, t.t("FACEIT refused PawnIO before 2.1. The current one is reported to pass, but FACEIT can change its list.", "A FACEIT a 2.1 előtti PawnIO-t tiltotta. A mostani a visszajelzések szerint átmegy, de a FACEIT listája változhat.", "FACEIT, 2.1 öncesi PawnIO'yu engelliyordu. Şimdikinin sorunsuz çalıştığı bildiriliyor, ancak FACEIT listesini değiştirebilir.", "FACEIT은 2.1 이전 PawnIO를 차단했습니다. 현재 버전은 통과한다고 보고되었으나 FACEIT이 목록을 변경할 수 있습니다.")))
                .child(
                    Button::new("install")
                        .primary()
                        .disabled(self.busy)
                        .label(match self.ram_setup {
                            RamSetup::Outdated => t.t("Update the memory helper", "RAM segédprogram frissítése", "Bellek yardımcısını güncelle", "메모리 도우미 업데이트"),
                            _ => t.t("Turn memory lighting on", "RAM világítás bekapcsolása", "Bellek ışıklarını aç", "메모리 조명 켜기"),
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
                            .child(caption(l, t.t("Memory follows at once. Saving keeps the look without power.", "A RAM azonnal követi a beállítást. Mentés után áram nélkül is megőrzi.", "Bellek hemen değişir. Kaydedince görünüm elektriksiz de kalır.", "메모리에 즉시 적용됩니다. 저장하면 전원 차단 후에도 조명 설정이 유지됩니다.")))
                            .child(
                                Button::new("remove-ram")
                                    .ghost()
                                    .small()
                                    .disabled(self.busy)
                                    .label(t.t("Remove the driver", "Driver eltávolítása", "Sürücüyü kaldır", "드라이버 제거"))
                                    .on_click(cx.listener(|this, _, window, cx| this.remove_ram(window, cx))),
                            ),
                    )
            })
    }

    /// Memory's LEDs beside the others': the same patch on all of them, and what memory is sent for it.
    fn match_pane(&self, cx: &Context<Self>) -> impl IntoElement {
        let (l, t) = (&self.look, self.lang);
        let names = [t.t("Red", "Piros", "Kırmızı", "빨강"), t.t("Green", "Zöld", "Yeşil", "초록"), t.t("Blue", "Kék", "Mavi", "파랑"), t.t("White", "Fehér", "Beyaz", "흰색")];
        let patches = names.into_iter().enumerate().map(|(i, name)| {
            let c = paint(Match::PATCHES[i]);
            capsule(("patch", i), l, self.tuning == Some(i), l.accent)
                .px_3()
                .py_1()
                .flex()
                .items_center()
                .gap_2()
                .child(div().size(px(9.)).rounded_full().bg(c))
                .child(div().text_sm().child(name))
                .on_click(cx.listener(move |this, _, window, cx| this.tune(Some(i), window, cx)))
        });
        pane(l)
            .flex_none()
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(t.t("Match memory to the other lights", "A RAM színének igazítása a többi fényhez", "Belleği diğer ışıklara eşle", "메모리 색을 다른 조명과 맞추기")))
            .child(caption(l, t.t(
                "Different LEDs show the same colour in different tones. Choose a colour: all lights show it. Move the sliders until memory looks the same. White comes last.",
                "A különböző LED-ek ugyanazt a színt más tónusban mutatják. Válassz egy színt: minden fény azt mutatja. Húzd a csúszkákat, amíg a RAM ugyanolyan nem lesz. A fehér legyen az utolsó.",
                "Farklı LED'ler aynı rengi farklı tonda gösterir. Bir renk seçin: tüm ışıklar onu gösterir. Bellek aynı görünene kadar kaydırıcıları oynatın. Beyazı en sona bırakın.", "LED마다 같은 색을 다른 색조로 표시합니다. 색을 선택하면 모든 조명이 해당 색을 표시합니다. 메모리 색이 같아 보일 때까지 슬라이더를 조절하세요. 흰색은 마지막에 맞추세요.")))
            .child(h_flex().flex_wrap().gap_1().children(patches).child(div().flex_1()).when(self.state.ram_match != Match::default(), |d| {
                d.child(
                    Button::new("reset-match")
                        .ghost()
                        .small()
                        .label(t.t("Reset", "Alaphelyzet", "Sıfırla", "초기화"))
                        .on_click(cx.listener(|this, _, window, cx| this.reset_match(window, cx))),
                )
            }))
            .when_some(self.tuning, |d, patch| {
                let row = self.state.ram_match.row(patch);
                d.children((0..3).map(|i| {
                    h_flex()
                        .gap_3()
                        .child(caption(l, names[i]).w(px(64.)).flex_none())
                        .child(div().flex_1().child(self.track(Knob::Tune(i), f32::from(row[i]) / 255., cx)))
                        .child(caption(l, row[i].to_string()).w(px(28.)).flex_none())
                }))
                .child(
                    h_flex().justify_end().child(
                        Button::new("match-done")
                            .primary()
                            .small()
                            .label(t.t("Done", "Kész", "Tamam", "완료"))
                            .on_click(cx.listener(|this, _, window, cx| this.tune(None, window, cx))),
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
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(t.t("rustyglow will install the PawnIO driver", "A rustyglow telepíti a PawnIO drivert", "rustyglow PawnIO sürücüsünü yükleyecek", "rustyglow에서 PawnIO 드라이버를 설치합니다")))
            .child(div().text_sm().child(t.t("The lights on memory modules can only be reached through a kernel driver. rustyglow brings PawnIO 2.2.0 for this: a trustworthy, signed, open-source driver that only runs modules signed by its author.", "A RAM modulok fényeit csak kernel driveren át lehet elérni. A rustyglow ehhez a PawnIO 2.2.0-t hozza: megbízható, aláírt, nyílt forrású driver, és csak a készítője által aláírt modulokat futtat.", "Bellek modüllerinin ışıklarına yalnızca bir çekirdek sürücüsüyle erişilebilir. rustyglow bunun için PawnIO 2.2.0 ile gelir: güvenilir, imzalı, açık kaynak bir sürücüdür ve yalnızca yazarının imzaladığı modülleri çalıştırır.", "메모리 모듈의 조명에는 커널 드라이버를 통해서만 접근할 수 있습니다. rustyglow는 이를 위해 신뢰할 수 있는 서명된 오픈 소스 드라이버 PawnIO 2.2.0을 제공합니다. 이 드라이버는 제작자가 서명한 모듈만 실행합니다.")))
            .child(div().text_sm().child(t.t("Windows will ask for permission. The motherboard's lights work without the driver, and you can remove it any time on the Memory page.", "A Windows engedélyt fog kérni. Az alaplap fényei a driver nélkül is működnek, és a RAM oldalon bármikor eltávolíthatod.", "Windows izin isteyecek. Anakartın ışıkları sürücü olmadan da çalışır ve sürücüyü Bellek sayfasından istediğiniz zaman kaldırabilirsiniz.", "Windows에서 권한을 요청합니다. 메인보드 조명은 드라이버 없이도 작동하며, 메모리 페이지에서 언제든 드라이버를 제거할 수 있습니다.")))
            .child(caption(l, t.t("Anti-cheats keep their own driver lists. FACEIT refused PawnIO before 2.1; the current one is reported to pass.", "Az anti-cheatek saját driverlistát vezetnek. A FACEIT a 2.1 előtti PawnIO-t tiltotta; a mostani a visszajelzések szerint átmegy.", "Hile önleme programlarının kendi sürücü listeleri vardır. FACEIT, 2.1 öncesi PawnIO'yu engelliyordu; şimdikinin sorunsuz çalıştığı bildiriliyor.", "안티 치트 프로그램은 자체 드라이버 목록을 관리합니다. FACEIT은 2.1 이전 PawnIO를 차단했으며 현재 버전은 통과한다고 보고되었습니다.")))
            .child(
                h_flex()
                    .mt_2()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("skip-driver")
                            .ghost()
                            .label(t.t("Skip memory lighting", "RAM világítás nélkül", "Bellek ışıkları olmadan devam et", "메모리 조명 건너뛰기"))
                            .on_click(cx.listener(|this, _, window, cx| this.answer(false, window, cx))),
                    )
                    .child(
                        Button::new("install-driver")
                            .primary()
                            .label(t.t("Install PawnIO", "PawnIO telepítése", "PawnIO'yu yükle", "PawnIO 설치"))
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
            .child(caption(
                &self.look,
                if changed { t.t("Shown, not saved yet", "Látszik, de még nincs mentve", "Gösteriliyor, henüz kaydedilmedi", "표시 중, 아직 저장하지 않음") } else { "" },
            ))
            .child(div().flex_1())
            .child(
                Button::new("revert")
                    .ghost()
                    .disabled(!changed || self.busy)
                    .label(t.t("Undo", "Visszavonás", "Geri al", "실행 취소"))
                    .on_click(cx.listener(|this, _, window, cx| this.revert(window, cx))),
            )
            .child(
                Button::new("save")
                    .primary()
                    .disabled(!changed || self.busy)
                    .label(t.t("Save to hardware", "Mentés a hardverbe", "Donanıma kaydet", "하드웨어에 저장"))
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
            Target::Custom => self.lights.is_some() && self.tab == Tab::Edit && self.preset().is_some(),
            _ => self.lights.is_some(),
        } && !self.settings;
        let custom = self.target == Target::Custom && !self.settings;
        let live = self.player.as_ref().and_then(|p| match p.failed() {
            Some(e) => Some(t.hid(e)),
            None if p.deaf() => Some(t.t("No sound output found, so the music effects stay dark.", "Nincs hangkimenet, ezért a zenés effektek sötétek maradnak.", "Ses çıkışı bulunamadı, bu yüzden müzik efektleri karanlık kalır.", "사운드 출력 장치를 찾을 수 없어 음악 효과의 조명이 꺼진 상태로 유지됩니다.")),
            None => None,
        });
        let other = self.other.map(|name| {
            let text = t.t("is running and can overwrite these colours.", "fut, és felülírhatja ezeket a színeket.", "çalışıyor ve bu renklerin üzerine yazabilir.", "실행 중이며 이 색을 덮어쓸 수 있습니다.");
            self.banner(true, format!("{name} {text}")).when(name == "Mystic Light", |d| {
                d.child(
                    Button::new("stop-mystic")
                        .outline()
                        .small()
                        .disabled(self.busy)
                        .label(t.t("Stop it", "Leállítás", "Durdur", "종료"))
                        .on_click(cx.listener(|this, _, window, cx| this.stop_mystic(window, cx))),
                )
            })
        });
        let report = |cx: &Context<Self>| {
            Button::new("report")
                .outline()
                .small()
                .label(t.t("Copy details", "Adatok másolása", "Ayrıntıları kopyala", "세부 정보 복사"))
                .on_click(cx.listener(|this, _, window, cx| this.copy_report(window, cx)))
        };
        let untried = self.untried().map(|name| {
            let text = t.t("support is new and was not tried on every board. If something is wrong, copy the details into a GitHub issue.", "támogatása új, nem minden lapon kipróbált. Ha valami nem jó, másold az adatokat egy GitHub hibajegybe.", "desteği yeni ve her kartta denenmedi. Bir sorun varsa ayrıntıları bir GitHub kaydına kopyalayın.", "지원이 새로 추가되어 모든 보드에서 테스트하지 못했습니다. 문제가 발생하면 세부 정보를 복사해 GitHub 이슈에 첨부하세요.");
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
                    .children(live.map(|text| self.banner(true, text.into())))
                    .when(self.settings, |d| d.child(self.settings_page(cx)))
                    .when(custom, |d| d.child(self.tabs(cx)))
                    .when(custom && self.tab == Tab::Library, |d| d.child(self.library(cx)))
                    .when(custom && self.tab == Tab::Places, |d| d.child(self.places_page(cx)))
                    .when(custom && self.tab == Tab::Edit && self.preset().is_none(), |d| d.child(self.no_preset()))
                    .when(usable, |d| d.child(self.strip(&s)))
                    .when(self.target == Target::Ram && !self.settings, |d| d.child(self.ram_pane(cx)))
                    .when(self.target == Target::Ram && usable && self.can_tune(), |d| d.child(self.match_pane(cx)))
                    .when_some(self.preset().filter(|_| custom && usable), |d, p| d.child(self.preset_bar(p, cx)).child(self.shows_pane(p, cx)))
                    .when(usable, |d| {
                        d.when(!custom, |d| d.child(self.effects_pane(&s, cx))).when(s.effect != Effect::Off, |d| {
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
