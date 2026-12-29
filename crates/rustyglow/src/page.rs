//! The Custom Panel in the left column, its page (a preset, the library, the lights in the case), and the settings.

use glow_core::live::{MAX_STEP, Motion, Show};
use glow_core::model::{Effect, MAX_BRIGHTNESS, Setting};
use glow_core::presets::{Group, Preset, READY};
use glow_core::sound::Sound;
use glow_core::store::View;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{App, Knob, Tab, Target};
use crate::look::{self, Material};
use crate::text::Lang;
use crate::view::{SWATCHES, capsule, caption, glow, pane};

/// Which group of the library an effect belongs to.
fn group_of(s: Show) -> Group {
    match s {
        _ if s.listens() => Group::Music,
        Show::Orbit | Show::Meteor | Show::Rain | Show::Scanner | Show::Chase | Show::Wipe | Show::Flow | Show::Ripple => Group::Motion,
        _ => Group::Calm,
    }
}

fn heading(text: impl Into<SharedString>) -> Div {
    div().text_sm().font_weight(FontWeight::SEMIBOLD).child(text.into())
}

impl App {
    fn time(&self) -> f32 {
        self.born.elapsed().as_secs_f32()
    }

    /// A row of small lights that shows what a look does.
    fn sample(&self, look: &Setting, motion: Option<&Motion>, n: usize, t: f32, sound: &Sound) -> Div {
        h_flex().gap(px(3.)).w_full().children((0..n).map(|i| {
            let c = self.led(look, motion, i, n, t, sound);
            let level = f32::from(c.r.max(c.g).max(c.b)) / 255.;
            div()
                .h(px(4.))
                .flex_1()
                .rounded_full()
                .bg(self.look.border)
                .child(div().size_full().rounded_full().bg(look::solid(c).opacity(level)))
        }))
    }

    // ---- the left column ----

    fn panel_row(&self, p: &Preset, cx: &Context<Self>) -> AnyElement {
        let (l, id) = (&self.look, p.id);
        let t = if self.state.panel.still { 0.9 } else { self.time() };
        let light = self.light(&self.shown(p.look.clone()));
        let chosen = self.target == Target::Custom && !self.settings && self.selected == Some(id);
        let plays = self.state.playing == Some(id);
        if self.renaming == Some(id) {
            return div().w_full().px_1().py_1().child(Input::new(&self.rename).small()).into_any_element();
        }
        capsule(("preset", id as usize), l, chosen, light)
            .map(|d| if self.state.panel.tiles { d.w(relative(0.485)) } else { d.w_full() })
            .px_3()
            .map(|d| if l.compact { d.py_1() } else { d.py_2() })
            .child(
                h_flex()
                    .gap_1()
                    .child(div().flex_1().min_w_0().text_sm().truncate().child(self.name_of(p)))
                    .when(plays, |d| d.child(div().size(px(7.)).flex_none().rounded_full().bg(l.accent).shadow(vec![glow(l.accent, 8., 1.)]))),
            )
            .child(self.sample(&p.look, p.motion.as_ref(), if self.state.panel.tiles { 6 } else { 12 }, t, &self.sound_for(Some(id), t)).mt_1p5())
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                if e.click_count() == 2 {
                    this.begin_rename(id, window, cx);
                } else {
                    this.use_preset(id, window, cx);
                }
            }))
            .into_any_element()
    }

    pub fn panel(&self, cx: &Context<Self>) -> impl IntoElement {
        let (l, t) = (&self.look, self.lang);
        let name = if self.state.panel.name.is_empty() { self.panel_word().to_owned() } else { self.state.panel.name.clone() };
        let shown: Vec<_> = self.state.panel.presets.iter().filter(|p| p.shown).collect();
        let hover = l.hover;
        pane(l)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .p_2()
            .gap_1()
            .child(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .child(
                        div()
                            .id("panel-title")
                            .tab_index(0)
                            .flex_1()
                            .min_w_0()
                            .px_2()
                            .py_1()
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover))
                            .focus_visible(move |s| s.bg(hover))
                            .child(heading(name).truncate())
                            .on_click(cx.listener(|this, _, window, cx| this.open_library(window, cx))),
                    )
                    .child(
                        Button::new("save-preset")
                            .ghost()
                            .small()
                            .icon(IconName::Plus)
                            .disabled(self.lights.is_none())
                            .tooltip(t.t("Save what is set now as a preset", "A mostani beállítás mentése presetként", "Şimdiki ayarı ön ayar olarak kaydet", "현재 설정을 프리셋으로 저장"))
                            .on_click(cx.listener(|this, _, window, cx| this.save_as_preset(window, cx))),
                    )
                    .child(
                        Button::new("open-library")
                            .ghost()
                            .small()
                            .icon(IconName::Search)
                            .tooltip(t.t("Preset library", "Presetkönyvtár", "Ön ayar kitaplığı", "프리셋 라이브러리"))
                            .on_click(cx.listener(|this, _, window, cx| this.open_library(window, cx))),
                    ),
            )
            .child(
                div()
                    .id("panel-presets")
                    .track_scroll(&self.panel_scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .map(|d| if self.state.panel.tiles { d.flex_wrap().content_start() } else { d.flex_col() })
                    .gap_1()
                    .when(shown.is_empty(), |d| {
                        d.child(div().p_2().child(caption(l, t.t(
                            "Nothing here yet. Tick presets in the library, or press + to keep what is set now.",
                            "Még üres. Pipálj ki preseteket a könyvtárban, vagy a + gombbal mentsd el a mostani beállítást.",
                            "Henüz boş. Kitaplıktan ön ayar işaretleyin ya da + ile şimdiki ayarı saklayın.", "아직 프리셋이 없습니다. 라이브러리에서 프리셋을 선택하거나 +를 눌러 현재 설정을 저장하세요."))))
                    })
                    .children(shown.into_iter().map(|p| self.panel_row(p, cx))),
            )
    }

    // ---- the page ----

    pub fn tabs(&self, cx: &Context<Self>) -> impl IntoElement {
        let (l, t) = (&self.look, self.lang);
        let all = [
            (Tab::Edit, t.t("Preset", "Preset", "Ön ayar", "프리셋")),
            (Tab::Library, t.t("Library", "Könyvtár", "Kitaplık", "라이브러리")),
            (Tab::Places, t.t("Lights in the case", "Fények a házban", "Kasadaki ışıklar", "케이스 내부 조명")),
        ];
        h_flex().flex_none().gap_1().children(all.into_iter().map(|(tab, name)| {
            capsule(SharedString::from(format!("tab-{tab:?}")), l, self.tab == tab, l.accent)
                .px_4()
                .py_1p5()
                .text_sm()
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.tab = tab;
                    cx.notify();
                }))
        }))
    }

    pub fn no_preset(&self) -> impl IntoElement {
        let t = self.lang;
        pane(&self.look).flex_none().p_5().child(caption(&self.look, t.t(
            "Choose a preset on the left to change it, tick some in the library, or press + to keep what is set now.",
            "Válassz egy presetet bal oldalt a szerkesztéshez, pipálj ki néhányat a könyvtárban, vagy a + gombbal mentsd el a mostani beállítást.",
            "Değiştirmek için soldan bir ön ayar seçin, kitaplıktan işaretleyin ya da + ile şimdiki ayarı saklayın.", "왼쪽에서 프리셋을 선택해 변경하거나 라이브러리에서 선택하거나 +를 눌러 현재 설정을 저장하세요.")))
    }

    /// What can be done with the preset, and where it runs.
    pub fn preset_bar(&self, p: &Preset, cx: &Context<Self>) -> impl IntoElement {
        let (l, t, id) = (&self.look, self.lang, p.id);
        let plays = self.state.playing == Some(id);
        let own = p.from.is_none();
        let sure = self.deleting == Some(id);
        let about = match (p.motion.is_some(), self.state.keep_playing) {
            (true, false) => t.t(
                "Live: rustyglow draws it while the window is open. Settings can keep it playing after that.",
                "Élő: a rustyglow rajzolja, amíg az ablak nyitva van. A Beállításokban utána is tovább mehet.",
                "Canlı: pencere açıkken rustyglow çizer. Ayarlar'dan sonrasında da sürdürülebilir.", "실시간: 창이 열려 있는 동안 rustyglow가 효과를 실행합니다. 설정에서 창을 닫은 후에도 계속 실행할 수 있습니다."),
            (true, true) => t.t(
                "Live: rustyglow draws it, also after the window is closed.",
                "Élő: a rustyglow rajzolja, az ablak bezárása után is.",
                "Canlı: rustyglow çizer, pencere kapandıktan sonra da.", "실시간: rustyglow가 창을 닫은 후에도 효과를 실행합니다."),
            _ => t.t(
                "Runs in the hardware: it stays when rustyglow is closed.",
                "A hardverben fut: a rustyglow bezárása után is megmarad.",
                "Donanımda çalışır: rustyglow kapanınca da kalır.", "하드웨어에서 실행: rustyglow를 닫아도 효과가 유지됩니다."),
        };
        pane(l)
            .flex_none()
            .px_4()
            .py_3()
            .flex()
            .flex_col()
            .gap_2()
            .child(caption(l, about))
            .child(
                h_flex()
                    .gap_1()
                    .flex_wrap()
                    .when(plays, |d| {
                        d.child(
                            Button::new("stop")
                                .outline()
                                .small()
                                .icon(IconName::Pause)
                                .label(t.t("Stop", "Leállítás", "Durdur", "중지"))
                                .on_click(cx.listener(|this, _, window, cx| this.stop_playing(window, cx))),
                        )
                    })
                    .when(!plays && p.motion.is_some(), |d| {
                        d.child(
                            Button::new("play")
                                .outline()
                                .small()
                                .icon(IconName::Play)
                                .label(t.t("Play", "Lejátszás", "Oynat", "재생"))
                                .on_click(cx.listener(move |this, _, window, cx| this.use_preset(id, window, cx))),
                        )
                    })
                    .child(
                        Button::new("rename")
                            .ghost()
                            .small()
                            .label(t.t("Rename", "Átnevezés", "Yeniden adlandır", "이름 변경"))
                            .on_click(cx.listener(move |this, _, window, cx| this.begin_rename(id, window, cx))),
                    )
                    .child(
                        Button::new("up")
                            .ghost()
                            .small()
                            .icon(IconName::ArrowUp)
                            .tooltip(t.t("Move up", "Feljebb", "Yukarı taşı", "위로 이동"))
                            .on_click(cx.listener(move |this, _, _, cx| this.move_preset(id, false, cx))),
                    )
                    .child(
                        Button::new("down")
                            .ghost()
                            .small()
                            .icon(IconName::ArrowDown)
                            .tooltip(t.t("Move down", "Lejjebb", "Aşağı taşı", "아래로 이동"))
                            .on_click(cx.listener(move |this, _, _, cx| this.move_preset(id, true, cx))),
                    )
                    .when(p.is_changed(), |d| {
                        d.child(
                            Button::new("restore-ready")
                                .ghost()
                                .small()
                                .label(t.t("Back to the original", "Eredeti visszaállítása", "Aslına döndür", "기본값 복원"))
                                .on_click(cx.listener(|this, _, window, cx| this.restore_ready(window, cx))),
                        )
                    })
                    .child(div().flex_1())
                    .when(!own, |d| {
                        d.child(
                            Button::new("hide")
                                .ghost()
                                .small()
                                .label(t.t("Take off the panel", "Levétel a panelről", "Panelden kaldır", "패널에서 제거"))
                                .on_click(cx.listener(move |this, _, window, cx| this.show_own(id, false, window, cx))),
                        )
                    })
                    .when(own, |d| {
                        d.child(
                            Button::new("delete")
                                .small()
                                .map(|b| if sure { b.danger() } else { b.ghost() })
                                .label(if sure {
                                    t.t("Really delete?", "Biztosan törlöd?", "Silinsin mi?", "정말 삭제하시겠습니까?")
                                } else {
                                    t.t("Delete", "Törlés", "Sil", "삭제")
                                })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if this.deleting == Some(id) {
                                        this.delete_preset(id, window, cx);
                                    } else {
                                        this.deleting = Some(id);
                                        cx.notify();
                                    }
                                })),
                        )
                    }),
            )
    }

    /// Our own effects by group, then the controller's.
    pub fn shows_pane(&self, p: &Preset, cx: &Context<Self>) -> impl IntoElement {
        let (l, t) = (&self.look, self.time());
        let light = self.light(&self.shown(p.look.clone()));
        let pill = |id: String, name: &'static str, look: Setting, motion: Option<Motion>, chosen: bool| {
            let at = if chosen { t } else { 0.9 };
            let sample = self.sample(&look, motion.as_ref(), 7, at, &if chosen { self.sound_for(Some(p.id), t) } else { Sound::demo(at) });
            let effect = look.effect;
            capsule(SharedString::from(id), l, chosen, light)
                .w(px(122.))
                .flex_grow(1.)
                .max_w(px(176.))
                .px_3()
                .py_1p5()
                .child(div().text_sm().truncate().child(name))
                .child(sample.mt_1p5())
                .on_click(cx.listener(move |this, _, window, cx| this.set_show(motion.clone(), effect, window, cx)))
        };
        let bright = Setting { brightness: MAX_BRIGHTNESS, speed: 1, ..p.look.clone() };
        let mut all = v_flex().gap_2();
        for g in [Group::Music, Group::Motion, Group::Calm] {
            let pills = Show::ALL.into_iter().filter(|s| group_of(*s) == g).map(|s| {
                let chosen = p.motion.as_ref().is_some_and(|m| m.show == s);
                let motion = match &p.motion {
                    Some(m) if chosen => m.clone(),
                    Some(m) => Motion { across: Motion::new(s).across, show: s, ..m.clone() },
                    None => Motion::new(s),
                };
                let look = Setting { effect: Effect::Wave, ..bright.clone() };
                pill(format!("show-{s:?}"), self.lang.show(s), look, Some(motion), chosen)
            });
            all = all.child(caption(l, self.lang.group(g))).child(h_flex().flex_wrap().gap_1p5().children(pills.collect::<Vec<_>>()));
        }
        let own = self.effects().into_iter().map(|e| {
            let chosen = p.motion.is_none() && p.look.effect == e;
            pill(format!("own-{e:?}"), self.lang.effect(e), self.shown(Setting { effect: e, ..bright.clone() }), None, chosen)
        });
        pane(l).flex_none().p_3().child(
            all.child(caption(l, self.lang.group(Group::Hardware))).child(h_flex().flex_wrap().gap_1p5().children(own.collect::<Vec<_>>())),
        )
    }

    /// The controls only a live effect has.
    pub fn motion_controls(&self, m: &Motion, cx: &Context<Self>) -> Div {
        let t = self.lang;
        let turn = |id: &'static str, name: &'static str, on: bool, set: fn(&mut Motion, bool)| {
            Switch::new(id).small().checked(on).label(name).on_click(cx.listener(move |this, on: &bool, window, cx| {
                let on = *on;
                this.edit_motion(window, cx, |m| set(m, on));
            }))
        };
        v_flex()
            .gap_4()
            .when(m.show.listens(), |d| {
                d.child(self.level("react", t.t("Sensitivity", "Érzékenység", "Duyarlılık", "감도"), 0..=MAX_STEP, m.react, |this, n, window, cx| {
                    this.edit_motion(window, cx, |m| m.react = n)
                }, cx))
            })
            .when(m.show.has_size(), |d| {
                d.child(self.level("size", t.t("Length", "Hossz", "Uzunluk", "길이"), 0..=MAX_STEP, m.size, |this, n, window, cx| {
                    this.edit_motion(window, cx, |m| m.size = n)
                }, cx))
            })
            .when(m.show.travels(), |d| {
                d.child(
                    v_flex()
                        .gap_2()
                        .child(turn("across", t.t("Run through all headers", "Végig az összes csatlakozón", "Tüm bağlantılardan geç", "모든 헤더에서 연속 실행"), m.across, |m, on| m.across = on))
                        .child(turn("mirror", t.t("From the middle", "Középről kifelé", "Ortadan dışa", "가운데부터"), m.mirror, |m, on| m.mirror = on))
                        .child(turn("reverse", t.t("Backwards", "Visszafelé", "Ters yön", "역방향"), m.reverse, |m, on| m.reverse = on)),
                )
            })
    }

    pub fn library(&self, cx: &Context<Self>) -> impl IntoElement {
        let (l, t) = (&self.look, self.lang);
        let search = self.find.read(cx).value().to_string();
        let chip = |id: &'static str, name: &'static str, g: Option<Group>| {
            capsule(id, l, self.group == g, l.accent).px_3().py_1().text_xs().child(name).on_click(cx.listener(move |this, _, _, cx| {
                this.group = g;
                cx.notify();
            }))
        };
        let words = search.to_lowercase();
        let mine = self.state.panel.presets.iter().filter(|p| p.from.is_none() && self.group.is_none());
        let mine = mine.filter(|p| words.split_whitespace().all(|w| p.name.to_lowercase().contains(w)));
        let mine: Vec<_> = mine.map(|p| {
            let id = p.id;
            self.tick_card(format!("own-{id}"), p.name.clone(), p, p.shown, cx.listener(move |this, on: &bool, window, cx| this.show_own(id, *on, window, cx)))
        }).collect();
        let ready: Vec<_> = READY
            .iter()
            .filter(|r| self.group.is_none_or(|g| g == r.group) && r.matches(&search))
            .map(|r| {
                let on = self.state.panel.is_ticked(r);
                let p = r.preset(0);
                self.tick_card(format!("ready-{}", r.id), t.ready(r).to_owned(), &p, on, cx.listener(move |this, on: &bool, window, cx| this.tick(r, *on, window, cx)))
            })
            .collect();
        let none = mine.is_empty() && ready.is_empty();
        v_flex()
            .gap_3()
            .child(
                pane(l)
                    .flex_none()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(Input::new(&self.find).prefix(IconName::Search).cleanable(true))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_1()
                            .child(chip("group-all", t.t("All", "Mind", "Tümü", "전체"), None))
                            .children(Group::ALL.into_iter().zip(["group-music", "group-motion", "group-calm", "group-hardware"]).map(|(g, id)| chip(id, t.group(g), Some(g)))),
                    )
                    .child(caption(l, t.t(
                        "Tick a preset to put it on the panel.",
                        "Pipáld ki a presetet, és megjelenik a panelen.",
                        "Panele koymak için ön ayarı işaretleyin.", "프리셋을 선택하여 패널에 추가하세요."))),
            )
            .when(!mine.is_empty(), |d| {
                d.child(caption(l, t.t("Saved by you", "Saját mentések", "Sizin kaydettikleriniz", "사용자 저장"))).child(h_flex().flex_wrap().gap_2().children(mine))
            })
            .child(h_flex().flex_wrap().gap_2().children(ready))
            .when(none, |d| d.child(caption(l, t.t("No preset with that name.", "Nincs ilyen nevű preset.", "Bu adda ön ayar yok.", "해당 이름의 프리셋이 없습니다."))))
    }

    pub fn places_page(&self, cx: &Context<Self>) -> impl IntoElement {
        let (l, t) = (&self.look, self.lang);
        let all = self.places();
        let last = all.len().saturating_sub(1);
        let rows: Vec<_> = all
            .iter()
            .enumerate()
            .map(|(i, (_, p))| {
                h_flex()
                    .gap_2()
                    .py_1()
                    .child(caption(l, format!("{}.", i + 1)).w(px(18.)))
                    .child(div().flex_1().min_w_0().text_sm().truncate().child(p.name.clone()))
                    .child(
                        Switch::new(("place-back", i))
                            .small()
                            .checked(p.reverse)
                            .label(t.t("Backwards", "Visszafelé", "Ters yön", "역방향"))
                            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                let on = *on;
                                this.set_places(cx, |v| v[i].reverse = on)
                            })),
                    )
                    .child(
                        Switch::new(("place-on", i))
                            .small()
                            .checked(p.on)
                            .label(t.t("Used", "Részt vesz", "Kullanılsın", "사용 중"))
                            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                let on = *on;
                                this.set_places(cx, |v| v[i].on = on)
                            })),
                    )
                    .child(
                        Button::new(("place-up", i))
                            .ghost()
                            .small()
                            .icon(IconName::ArrowUp)
                            .disabled(i == 0)
                            .tooltip(t.t("Move up", "Feljebb", "Yukarı taşı", "위로 이동"))
                            .on_click(cx.listener(move |this, _, _, cx| this.set_places(cx, |v| v.swap(i, i - 1)))),
                    )
                    .child(
                        Button::new(("place-down", i))
                            .ghost()
                            .small()
                            .icon(IconName::ArrowDown)
                            .disabled(i == last)
                            .tooltip(t.t("Move down", "Lejjebb", "Aşağı taşı", "아래로 이동"))
                            .on_click(cx.listener(move |this, _, _, cx| this.set_places(cx, |v| v.swap(i, i + 1)))),
                    )
            })
            .collect();
        pane(l)
            .flex_none()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .child(heading(t.t("The way round the case", "Az út körbe a házban", "Kasanın çevresindeki yol", "케이스 내부 배치 순서")))
            .child(caption(l, t.t(
                "Live effects that run through all headers follow this order. Put the headers in the order their fans and strips sit in the case. If one runs the wrong way, turn on “Backwards”.",
                "Az összes csatlakozón végigfutó élő effektek ezt a sorrendet követik. Tedd a csatlakozókat abba a sorrendbe, ahogy a ventilátoraik és szalagjaik a házban ülnek. Ha valamelyik rossz irányba fut, kapcsold be a „Visszafelé” opciót.",
                "Tüm bağlantılardan geçen canlı efektler bu sırayı izler. Bağlantıları, fanlarının ve şeritlerinin kasadaki sırasına göre dizin. Biri ters yöne akıyorsa “Ters yön” seçeneğini açın.", "모든 헤더를 통과하는 실시간 효과는 이 순서를 따릅니다. 팬과 조명 스트립이 케이스에 배치된 순서대로 헤더를 정렬하세요. 방향이 반대이면 \"역방향\"을 켜세요.")))
            .child(caption(l, t.t(
                "Set the number of LEDs on each header's own page. Memory runs its own closest effect.",
                "A LED-ek számát az egyes csatlakozók saját oldalán állítsd be. A RAM a saját, leginkább hasonló effektjét futtatja.",
                "LED sayısını her bağlantının kendi sayfasında ayarlayın. Bellek kendi en yakın efektini çalıştırır.", "각 헤더의 페이지에서 LED 수를 설정하세요. 메모리 조명은 가장 유사한 자체 효과를 실행합니다.")))
            .when(rows.is_empty(), |d| {
                d.child(caption(l, t.t("No light here can show a live effect.", "Itt egyik fény sem tud élő effektet mutatni.", "Buradaki hiçbir ışık canlı efekt gösteremez.", "실시간 효과를 지원하는 조명이 없습니다.")))
            })
            .children(rows)
    }

    // ---- settings ----

    fn section(&self, name: &'static str) -> Div {
        pane(&self.look).flex_none().p_4().flex().flex_col().gap_3().child(heading(name))
    }

    /// One of several values, side by side.
    fn choice<T: Clone + PartialEq + 'static>(
        &self,
        id: &'static str,
        name: &'static str,
        now: T,
        all: Vec<(SharedString, T)>,
        set: fn(&mut App, T, &mut Window, &mut Context<App>),
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let l = &self.look;
        v_flex().gap_1().child(caption(l, name)).child(h_flex().flex_wrap().gap_1().children(all.into_iter().enumerate().map(|(i, (name, v))| {
            capsule((id, i), l, now == v, l.accent)
                .px_3()
                .py_1()
                .text_sm()
                .child(name)
                .on_click(cx.listener(move |this, _, window, cx| set(this, v.clone(), window, cx)))
        })))
    }

    fn turn_on(&self, id: &'static str, name: &'static str, about: &'static str, on: bool, set: fn(&mut App, bool, &mut Window, &mut Context<App>), cx: &Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_1()
            .child(Switch::new(id).small().checked(on).label(name).on_click(cx.listener(move |this, on: &bool, window, cx| set(this, *on, window, cx))))
            .when(!about.is_empty(), |d| d.child(caption(&self.look, about)))
    }

    pub fn settings_page(&self, cx: &Context<Self>) -> impl IntoElement {
        let (l, t) = (&self.look, self.lang);
        let (view, panel) = (&self.state.view, &self.state.panel);
        let follow: SharedString = t.t("As in rustyfiles", "Mint a rustyfiles", "rustyfiles gibi", "rustyfiles 설정 따르기").into();

        let mut languages: Vec<(SharedString, Option<String>)> = vec![(t.t("Automatic", "Automatikus", "Otomatik", "자동").into(), None)];
        languages.extend(Lang::ALL.map(|(code, name)| (name.into(), Some(code.to_owned()))));
        let language = self.section(t.t("Language", "Nyelv", "Dil", "언어")).child(self.choice(
            "language",
            t.t("Automatic follows rustyfiles, or Windows without it.", "Az automatikus a rustyfilest követi, nélküle a Windowst.", "Otomatik, rustyfiles'ı izler; yoksa Windows'u.", "자동 설정은 rustyfiles를 따르며, 없는 경우 Windows 언어를 따릅니다."),
            self.state.lang.clone(),
            languages,
            |this, code, window, cx| this.set_language(code.as_deref(), window, cx),
            cx,
        ));

        let custom = self
            .section(self.panel_word())
            .child(self.turn_on(
                "panel-on",
                t.t("Show the Custom Panel", "Egyéni panel megjelenítése", "Özel paneli göster", "사용자 지정 패널 표시"),
                t.t(
                    "Presets one click away in the left column: music, meteors, light going round the case, and your own.",
                    "Egykattintásos presetek a bal oszlopban: zenére mozgó fények, meteorok, körbefutó fény, és a sajátjaid.",
                    "Sol sütunda tek tıkla ön ayarlar: müzik, meteorlar, kasada dönen ışık ve sizinkiler.", "음악, 유성, 케이스 순환 조명, 사용자 프리셋을 왼쪽 열에서 한 번의 클릭으로 사용할 수 있습니다."),
                panel.on,
                |this, on, window, cx| {
                    if !on {
                        this.stop_playing(window, cx);
                    }
                    this.set_panel(cx, |p| p.on = on);
                },
                cx,
            ))
            .when(panel.on, |d| {
                d.child(v_flex().gap_1().child(caption(l, t.t("Name", "Név", "Ad", "이름"))).child(div().w(px(260.)).child(Input::new(&self.title).small())))
                    .child(self.choice(
                        "panel-place",
                        t.t("Place", "Hely", "Yer", "위치"),
                        panel.below,
                        vec![(t.t("Above the lights", "A fények fölött", "Işıkların üstünde", "조명 위에 표시").into(), false), (t.t("Below the lights", "A fények alatt", "Işıkların altında", "조명 아래에 표시").into(), true)],
                        |this, below, _, cx| this.set_panel(cx, |p| p.below = below),
                        cx,
                    ))
                    .child(self.choice(
                        "panel-shape",
                        t.t("Presets as", "Presetek formája", "Ön ayar biçimi", "프리셋 표시 형식"),
                        panel.tiles,
                        vec![(t.t("List", "Lista", "Liste", "목록").into(), false), (t.t("Tiles", "Csempék", "Kutucuklar", "타일").into(), true)],
                        |this, tiles, _, cx| this.set_panel(cx, |p| p.tiles = tiles),
                        cx,
                    ))
                    .child(self.turn_on("panel-moves", t.t("Moving previews", "Mozgó előnézetek", "Hareketli önizlemeler", "움직이는 미리 보기"), "", !panel.still, |this, on, _, cx| this.set_panel(cx, |p| p.still = !on), cx))
                    .child(self.turn_on(
                        "keep-playing",
                        t.t("Keep playing after the window is closed", "Az élő effekt az ablak bezárása után is menjen", "Pencere kapandıktan sonra da oynat", "창을 닫아도 재생 계속"),
                        t.t(
                            "A copy of rustyglow without a window then draws the live effect. With “Restore at sign-in” it starts with Windows as well. Off: the saved colours come back when you close the window.",
                            "Ilyenkor a rustyglow egy ablak nélküli példánya rajzolja az élő effektet. A „Betöltés belépéskor” opcióval a Windowszal együtt indul. Kikapcsolva: az ablak bezárásakor a mentett színek térnek vissza.",
                            "Bu durumda canlı efekti rustyglow'un penceresiz bir kopyası çizer. “Oturum açılışında geri yükle” ile Windows'la birlikte başlar. Kapalıyken pencereyi kapatınca kayıtlı renkler geri gelir.", "창이 없는 rustyglow 인스턴스가 실시간 효과를 실행합니다. \"로그인 시 복원\"을 켜면 Windows와 함께 시작합니다. 끄면 창을 닫을 때 저장한 색으로 돌아갑니다."),
                        self.state.keep_playing,
                        |this, on, _, cx| this.set_keep_playing(on, cx),
                        cx,
                    ))
            });

        let materials: Vec<(SharedString, Option<String>)> = std::iter::once((follow.clone(), None))
            .chain(Material::ALL.map(|(code, m)| {
                let name = match m {
                    Material::Glass => "HyperGlass",
                    Material::Mica => "Mica",
                    Material::MicaAlt => "Mica Alt",
                    Material::Acrylic => t.t("Acrylic", "Akril", "Akrilik", "아크릴"),
                    Material::Solid => t.t("Solid", "Tömör", "Düz", "단색"),
                };
                (name.into(), Some(code.to_owned()))
            }))
            .collect();
        let themes = [("light", t.t("Light", "Világos", "Açık", "밝게")), ("dark", t.t("Dark", "Sötét", "Koyu", "어둡게")), ("black", t.t("Black", "Fekete", "Siyah", "검정"))];
        let themes = std::iter::once((follow.clone(), None)).chain(themes.map(|(c, n)| (n.into(), Some(c.to_owned())))).collect();
        let sizes = std::iter::once((follow.clone(), None)).chain([87u8, 93, 100, 112, 125].map(|n| (format!("{n}%").into(), Some(n)))).collect();
        let corners = [(t.t("Square", "Szögletes", "Köşeli", "각진 모서리"), 4u8), (t.t("Soft", "Lágy", "Yumuşak", "약간 둥글게"), 10), (t.t("Round", "Kerek", "Yuvarlak", "둥글게"), 18), (t.t("Very round", "Nagyon kerek", "Çok yuvarlak", "매우 둥글게"), 26)];
        let accents = SWATCHES.into_iter().enumerate().map(|(i, c)| {
            let (edge, chosen) = (l.text, view.accent == Some(c));
            div()
                .id(("accent", i))
                .tab_index(0)
                .size(px(22.))
                .rounded_full()
                .cursor_pointer()
                .border_2()
                .border_color(if chosen { edge } else { white().opacity(0.25) })
                .focus_visible(move |s| s.border_color(edge))
                .bg(look::solid(c))
                .on_click(cx.listener(move |this, _, window, cx| this.set_view(window, cx, |v| v.accent = Some(c))))
        });
        let glass = [
            t.t("Frost", "Homályosság", "Bulanıklık", "흐림"),
            t.t("Tint", "Színezés", "Ton", "색조"),
            t.t("Edge refraction", "Fénytörés a széleken", "Kenar kırılması", "가장자리 굴절"),
            t.t("Saturation", "Színtelítettség", "Renk doygunluğu", "채도"),
            t.t("Surface", "Felület", "Yüzey örtüsü", "표면"),
        ];
        let looks = self
            .section(t.t("Look", "Megjelenés", "Görünüm", "모양"))
            .child(self.choice("theme", t.t("Theme", "Téma", "Tema", "테마"), view.theme.clone(), themes, |this, v, window, cx| this.set_view(window, cx, |w| w.theme = v), cx))
            .child(
                v_flex().gap_1().child(caption(l, t.t("Accent colour", "Kiemelőszín", "Vurgu rengi", "강조 색"))).child(
                    h_flex()
                        .flex_wrap()
                        .gap_1p5()
                        .child(capsule("accent-follow", l, view.accent.is_none(), l.accent).px_3().py_1().text_sm().child(follow).on_click(
                            cx.listener(|this, _, window, cx| this.set_view(window, cx, |v| v.accent = None)),
                        ))
                        .children(accents)
                        .child(div().w(px(88.)).child(Input::new(&self.accent).small())),
                ),
            )
            .child(self.choice("material", t.t("Window material", "Ablak anyaga", "Pencere malzemesi", "창 재질"), view.material.clone(), materials, |this, v, window, cx| this.set_view(window, cx, |w| w.material = v), cx))
            .when(self.look.material == Material::Glass, |d| {
                d.children(glass.into_iter().enumerate().map(|(i, name)| {
                    h_flex()
                        .gap_3()
                        .child(caption(l, name).w(px(150.)).flex_none())
                        .child(div().flex_1().child(self.track(Knob::Glass(i), l.glass[i] / 100., cx)))
                        .child(caption(l, format!("{:.0}", l.glass[i])).w(px(28.)).flex_none())
                }))
            })
            .child(self.choice("text-size", t.t("Text size", "Betűméret", "Yazı boyutu", "텍스트 크기"), view.text_percent, sizes, |this, v, window, cx| this.set_view(window, cx, |w| w.text_percent = v), cx))
            .child(self.choice(
                "corners",
                t.t("Corners", "Sarkok", "Köşeler", "모서리"),
                view.round.unwrap_or(18),
                corners.map(|(n, v)| (n.into(), v)).into(),
                |this, v, window, cx| this.set_view(window, cx, |w| w.round = Some(v)),
                cx,
            ))
            .child(self.turn_on("compact", t.t("Compact window", "Tömör elrendezés", "Kompakt pencere", "작은 창"), "", view.compact, |this, on, window, cx| this.set_view(window, cx, |w| w.compact = on), cx))
            .child(
                h_flex().child(
                    Button::new("reset-look")
                        .outline()
                        .small()
                        .disabled(*view == View::default())
                        .label(t.t("Reset the look", "Megjelenés visszaállítása", "Görünümü sıfırla", "모양 초기화"))
                        .on_click(cx.listener(|this, _, window, cx| this.set_view(window, cx, |v| *v = View::default()))),
                ),
            );

        let start = self.section(t.t("With Windows", "Indulás a Windowszal", "Windows ile birlikte", "Windows와 함께")).child(self.turn_on(
            "restore",
            t.t("Restore at sign-in", "Betöltés belépéskor", "Oturum açılışında geri yükle", "로그인 시 복원"),
            t.t("Only for hardware that forgets its look without power. Runs once and exits.", "Csak akkor kell, ha a hardver áram nélkül elfelejti a színt. Egyszer lefut, majd kilép.", "Yalnızca elektriksiz kalınca görünümünü unutan donanım için. Bir kez çalışır ve kapanır.", "전원이 차단되면 조명 설정이 초기화되는 하드웨어에만 사용합니다. 한 번 실행한 후 종료합니다."),
            self.state.restore,
            |this, on, _, cx| this.set_restore(on, cx),
            cx,
        ));
        v_flex().gap_3().child(custom).child(looks).child(language).child(start)
    }

    fn tick_card(&self, id: String, name: String, p: &Preset, on: bool, set: impl Fn(&bool, &mut Window, &mut gpui_kit::App) + 'static) -> Div {
        let time = self.time();
        pane(&self.look)
            .w(px(210.))
            .flex_grow(1.)
            .max_w(px(340.))
            .rounded(px(12.))
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .child(Checkbox::new(SharedString::from(id)).checked(on).label(name).on_click(set))
            .child(self.sample(&p.look, p.motion.as_ref(), 14, time, &Sound::demo(time)))
    }
}
