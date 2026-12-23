use crate::*;
use super::*;

impl NiuDrop {
    pub(crate) fn about_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let about_msg = self.about_update_msg.clone();
        let auto_update = self.settings.auto_update;
        let has_new_update = self.update_info.as_ref().is_some_and(|(tag, _, _)| {
            version_gt(tag.trim_start_matches(['v', 'V']), env!("CARGO_PKG_VERSION"))
        });
        div()
            .id("about-scroll")
            .flex()
            .flex_col()
            .flex_grow(1.)
            .w_full()
            .min_w_0()
            .px(px(18.))
            .py(px(14.))
            .gap(px(10.))
            .overflow_y_scroll()
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("关于"),
            )
            // 版本卡
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .card_style()
                    .px(px(14.))
                    .py(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .w(px(42.))
                                    .h(px(42.))
                                    .rounded(px(11.))
                                    .bg(rgb(0x2c2c33))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(nav_svg(SVG_NIU_LOGO, 30., 0xffffff)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_grow(1.)
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .w_full()
                                            .h(px(22.))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .h(px(22.))
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(6.))
                                                    .child(
                                                        div()
                                                            .h(px(22.))
                                                            .flex()
                                                            .items_center()
                                                            .text_size(px(15.))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .child("NiuDrop"),
                                                    )
                                                    .child(
                                                        div()
                                                            .h(px(22.))
                                                            .flex()
                                                            .items_center()
                                                            .text_size(px(12.))
                                                            .text_color(rgb(MUTED))
                                                            .child("牛投"),
                                                    )
                                                    .child(
                                                        div()
                                                            .h(px(22.))
                                                            .flex()
                                                            .items_center()
                                                            .text_size(px(11.5))
                                                            .text_color(rgb(MUTED))
                                                            .child(env!("CARGO_PKG_VERSION")),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .h(px(22.))
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(8.))
                                                    .child(
                                                        div()
                                                            .h(px(22.))
                                                            .flex()
                                                            .items_center()
                                                            .flex_none()
                                                            .text_size(px(12.))
                                                            .text_color(rgb(0x3a3a40))
                                                            .child("自动检查更新"),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("sw-auto-update")
                                                            .h(px(22.))
                                                            .flex()
                                                            .items_center()
                                                            .cursor_pointer()
                                                            .child(toggle_switch(auto_update))
                                                            .on_click(cx.listener(|this, _, _, cx| {
                                                                let next = !this.settings.auto_update;
                                                                this.settings.auto_update = next;
                                                                save_settings(&this.settings);
                                                                if next {
                                                                    this.update_dismissed = false;
                                                                    this.about_update_msg = "已开启自动检查更新，正在检查…".into();
                                                                    spawn_update_check(this.tx.clone(), true);
                                                                } else {
                                                                    this.update_info = None;
                                                                    this.update_dismissed = false;
                                                                    this.about_update_msg = "已关闭自动检查更新".into();
                                                                    tray::set_update_available(None);
                                                                }
                                                                cx.notify();
                                                            })),
                                                    )
                                                    .child(
                                                        div()
                                                            .h(px(22.))
                                                            .flex()
                                                            .items_center()
                                                            .w(px(14.))
                                                            .text_size(px(12.))
                                                            .text_color(rgb(MUTED))
                                                            .child(if auto_update { "开" } else { "关" }),
                                                    ),
                                            ),
                                    ),
                            ),
                    )
                    .when(!about_msg.is_empty(), |card| {
                        let mut block = div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(0x2f8f6b))
                                    .child(about_msg),
                            );
                        if has_new_update {
                            block = block.child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .flex_wrap()
                                    .gap(px(5.))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(rgb(MUTED))
                                            .child("蓝奏云："),
                                    )
                                    .child(
                                        div()
                                            .id("about-lanzou-link")
                                            .cursor_pointer()
                                            .text_size(px(11.5))
                                            .text_color(rgb(0x1a73e8))
                                            .child(LANZOU_URL)
                                            .on_click(cx.listener(|_, _, _, _| {
                                                open_url(LANZOU_URL);
                                            })),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(rgb(MUTED))
                                            .child(format!("提取码：{LANZOU_CODE}")),
                                    ),
                            );
                        }
                        card.child(block)
                    })
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(rgb(MUTED))
                            .w_full()
                            .child("只做小米 / 华为 手机 / 平板 ↔ 电脑互传的轻量 Windows 客户端"),
                    ),
            )
            // 项目链接
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .card_style()
                    .px(px(14.))
                    .py(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(FG))
                            .child("NiuDrop 官网 · GitHub 仓库"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(6.))
                            .child(
                                chip_button(("lk1", 1), "官网").on_click(cx.listener(|_, _, _, _| {
                                    open_url("https://niudrop.9niu.top");
                                })),
                            )
                            .child(
                                chip_button(("lk2", 2), "GitHub 仓库").on_click(cx.listener(
                                    |_, _, _, _| {
                                        open_url("https://github.com/niustark/Niudrop");
                                    },
                                )),
                            )
                            .child(
                                chip_button(("lk4", 4), "发行版").on_click(cx.listener(
                                    |_, _, _, _| {
                                        open_url("https://github.com/niustark/Niudrop/releases");
                                    },
                                )),
                            ),
                    ),
            )
            // 开源与许可
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(FG))
                    .child("开源与许可"),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .card_style()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .px(px(14.))
                            .py(px(12.))
                            .border_b_1()
                            .border_color(rgb(0xf3f3f5))
                            .child(icon("▤", 14., 0x5a5a62))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_grow(1.)
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(FG))
                                            .child("许可证"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(rgb(MUTED))
                                            .w_full()
                                            .child("主程序遵循 GNU 通用公共许可证第 2 版（GPL-2.0-only）。"),
                                    ),
                            )
                            .child(
                                chip_button(("btn-license", 1), "查看许可证").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        let mut notice = String::new();
                                        show_license_file("LICENSE-GPL-2.0.txt", LICENSE_TEXT, &mut notice);
                                        this.notice = notice;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .px(px(14.))
                            .py(px(12.))
                            .child(icon("◈", 14., 0x5a5a62))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_grow(1.)
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(FG))
                                            .child("第三方组件"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(rgb(MUTED))
                                            .w_full()
                                            .child("开源组件、许可声明与贡献者名单。"),
                                    ),
                            )
                            .child(
                                chip_button(("btn-third", 2), "查看许可声明").on_click(cx.listener(
                                    |this, _, _, cx| {
                                        let mut notice = String::new();
                                        show_license_file(
                                            "THIRD-PARTY-NOTICES.txt",
                                            THIRD_PARTY_TEXT,
                                            &mut notice,
                                        );
                                        this.notice = notice;
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(rgb(MUTED))
                    .w_full()
                    .child("NiuDrop 是 NekoDrop 的衍生作品（GPL-2.0）；华为分享与互传联盟部分源自 anDrop（GPL-3.0）。完整许可文本见安装目录 LICENSE、LICENSE-GPL-3.0.txt 与 THIRD-PARTY-NOTICES.txt。移动端不装 App：小米走系统互传 / 小米分享，华为走华为分享。"),
            )
    }
}
