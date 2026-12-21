//! Logicool ドライバの書き込み確認 — 指定した操作を 1 つずつ書いて、毎回読み戻す。
//! `cargo run -p devhub-hid --example logiwrite -- --stages 800,1200,1650,2400,3200@2`
//!
//! G502 X LIGHTSPEED (有線 046d:c098 / 受信機 046d:c547 の先) だけを対象にする。
//! 書く前に原本バックアップがそろっていることを確かめる (無ければ取る)。
//! 送るのは 0x8100 の fn6/fn7/fn8 (選択中プロファイルのセクタ 1 つ。`--enable-profile` のときは
//! ディレクトリのセクタ 0) と読み戻し、`--profile` を指定したときの fn3 (setCurrentProfile) だけ。
//! setMode は送らない。

use devhub_core::backend::DeviceDriver;
use devhub_core::model::*;
use devhub_hid::logitech;
use devhub_hid::transport;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

fn verdict(ok: bool) -> &'static str {
    if ok {
        "一致"
    } else {
        "不一致"
    }
}

fn hexs(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn main() {
    if std::env::args().len() < 3 {
        println!(
            "使い方: logiwrite [--profile n] [--stages a,b,c@n] [--key slot:mods:usage] [--mouse slot:right] [--wheel 11|12:hex8]..."
        );
        return;
    }
    // --device <名前の一部>: 対象 (既定は G502 X)。それ以外のデバイスには何も書かない。
    let all: Vec<String> = std::env::args().collect();
    let target = all
        .iter()
        .position(|a| a == "--device")
        .and_then(|i| all.get(i + 1).cloned())
        .unwrap_or_else(|| "G502 X".into());
    logitech::set_writes_enabled(true);
    let api = transport::open().expect("hidapi");
    let mut seen = vec![];
    for t in api.device_list().filter(|d| {
        d.vendor_id() == 0x046D
            && matches!(d.product_id(), 0xC098 | 0xC547 | 0xC355)
            && d.usage_page() == 0xFF00
            && d.usage() == 0x0002
    }) {
        if seen.contains(&t.path().to_owned()) {
            continue;
        }
        seen.push(t.path().to_owned());
        let wired = t.product_id() != 0xC547;
        let Ok(dev) = t.open_device(&api) else {
            continue;
        };
        let info = DeviceInfo {
            id: DeviceId("logiwrite".into()),
            kind: DeviceKind::Mouse,
            name: "LIGHTSPEED 受信機".into(),
            vendor: "Logicool".into(),
            model: "g502x-lightspeed".into(),
            vid: 0x046D,
            pid: t.product_id(),
            transport: if wired {
                Transport::Wired
            } else {
                Transport::Wireless24G
            },
            firmware: None,
            dongle_firmware: None,
            serial: None,
            driver: DriverKind::Logitech,
            supported: false,
            asleep: false,
            battery: None,
            board_id: None,
        };
        let Ok(d) = logitech::open(dev, info, None, Arc::new(Mutex::new(HashMap::new()))) else {
            continue;
        };
        let i = d.info();
        if !i.supported || !i.name.contains(target.as_str()) {
            println!("# 046d:{:04x} {:?} — 対象外", t.product_id(), i.name);
            continue;
        }
        println!("# 046d:{:04x} {:?}", t.product_id(), i.name);
        if d.caps().mouse.is_some() {
            let (_, saved, kept) = d.ensure_backup().expect("原本バックアップ");
            println!("== backup: 新規 {saved}・保存済み {kept}");
        }

        // 引数の順に 1 操作ずつ実行し、毎回読み戻す。
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut k = 0;
        let mut all_ok = true;
        while k < args.len() {
            let val = args.get(k + 1).cloned().unwrap_or_default();
            let s = d.read().expect("read");
            if args[k] == "--device" {
                k += 2;
                continue;
            }
            // --brightness <値>: 0x8040 fn2 → fn1 で読み戻し (キーボード)
            if args[k] == "--brightness" {
                let v: f32 = val.parse().expect("brightness");
                let r = d.apply(&Change::Setting {
                    id: "brightness".into(),
                    value: SettingValue::Num(v),
                });
                let now = d
                    .read()
                    .expect("read back")
                    .settings
                    .get("brightness")
                    .cloned();
                let ok = r.is_ok() && now == Some(SettingValue::Num(v));
                println!(
                    "== brightness {:?} -> {now:?}: {r:?} {}",
                    s.settings.get("brightness"),
                    verdict(ok)
                );
                k += 2;
                continue;
            }
            let ms = s.mouse.clone().expect("mouse state");
            match args[k].as_str() {
                // --profile <0 始まり>: 0x8100 fn3 setCurrentProfile
                // --enable-profile <0 始まり>: ディレクトリ (セクタ 0) で無効のプロファイルを有効にする。
                "--enable-profile" => {
                    let n: u8 = val.parse().expect("profile");
                    let r = d.enable_profile(n);
                    let names = d.read().expect("read back").profile.names;
                    println!(
                        "== enable profile {n}: {r:?} 名前={names:?} {}",
                        verdict(r.is_ok())
                    );
                    all_ok &= r.is_ok();
                }
                "--profile" => {
                    let n: u8 = val.parse().expect("profile");
                    let r = d.apply(&Change::Profile(n));
                    let now = d.read().expect("read back").profile.active;
                    let ok = r.is_ok() && now == n;
                    println!(
                        "== profile {} -> {n}: {r:?} 読み戻し={now} {}",
                        s.profile.active,
                        verdict(ok)
                    );
                    all_ok &= ok;
                }
                // --stages a,b,c@<既定の段>
                "--stages" => {
                    let (list, act) = val.split_once('@').expect("a,b,c@n");
                    let want: Vec<u32> = list.split(',').map(|x| x.parse().expect("dpi")).collect();
                    let active: usize = act.parse().expect("active");
                    let stages: Vec<_> = want
                        .iter()
                        .map(|&x| {
                            let mut st = ms.stages[0];
                            st.x = x;
                            if st.y.is_some() {
                                st.y = Some(x);
                            }
                            st
                        })
                        .collect();
                    let before: Vec<u32> = ms.stages.iter().map(|x| x.x).collect();
                    let r = d.apply(&Change::DpiStages { stages, active });
                    let m2 = d.read().expect("read back").mouse.expect("mouse");
                    let after: Vec<u32> = m2.stages.iter().map(|x| x.x).collect();
                    let ok = r.is_ok() && after == want && m2.active_stage == active;
                    println!(
                        "== stages {before:?} -> {after:?} 既定={}: {r:?} {}",
                        m2.active_stage,
                        verdict(ok)
                    );
                    all_ok &= ok;
                }
                // --key <ボタン番号>:<修飾 hex>:<HID usage hex>
                "--key" => {
                    let p: Vec<&str> = val.split(':').collect();
                    let slot: usize = p[0].parse().expect("slot");
                    let action = ButtonAction::Key(KeyStroke {
                        mods: u8::from_str_radix(p[1], 16).expect("mods"),
                        usage: u16::from_str_radix(p[2], 16).expect("usage"),
                    });
                    let r = d.apply(&Change::Button {
                        slot,
                        action: action.clone(),
                    });
                    let m2 = d.read().expect("read back").mouse.expect("mouse");
                    let same_others =
                        (0..ms.buttons.len()).all(|i| i == slot || ms.buttons[i] == m2.buttons[i]);
                    let ok = r.is_ok() && m2.buttons[slot] == action && same_others;
                    println!(
                        "== button {slot}: {:?} -> {:?}: {r:?} {}",
                        ms.buttons[slot],
                        m2.buttons[slot],
                        verdict(ok)
                    );
                    all_ok &= ok;
                }
                // --mouse <ボタン番号>:<left|right|middle|back|forward>
                "--mouse" => {
                    let (s, name) = val.split_once(':').expect("slot:name");
                    let slot: usize = s.parse().expect("slot");
                    let f = match name {
                        "left" => MouseFn::Left,
                        "right" => MouseFn::Right,
                        "middle" => MouseFn::Middle,
                        "back" => MouseFn::Back,
                        "forward" => MouseFn::Forward,
                        other => panic!("不明なマウスボタン: {other}"),
                    };
                    let action = ButtonAction::Mouse(f);
                    let r = d.apply(&Change::Button {
                        slot,
                        action: action.clone(),
                    });
                    let m2 = d.read().expect("read back").mouse.expect("mouse");
                    let same_others =
                        (0..ms.buttons.len()).all(|i| i == slot || ms.buttons[i] == m2.buttons[i]);
                    let ok = r.is_ok() && m2.buttons[slot] == action && same_others;
                    println!(
                        "== button {slot}: {:?} -> {:?}: {r:?} {}",
                        ms.buttons[slot],
                        m2.buttons[slot],
                        verdict(ok)
                    );
                    all_ok &= ok;
                }
                // --wheel <11|12>:<8 桁 hex> — 実験: ボタン欄の後ろのホイール欄を生で書く
                "--wheel" => {
                    let (s, hex) = val.split_once(':').expect("slot:hex");
                    let slot: usize = s.parse().expect("slot");
                    let v = u32::from_str_radix(hex, 16).expect("8 桁 hex");
                    let b = v.to_be_bytes();
                    let before = d.slot_raw(slot).expect("read slot");
                    let r = d.set_wheel_slot_raw(slot, b);
                    let now = d.slot_raw(slot).expect("read back slot");
                    let m2 = d.read().expect("read back").mouse.expect("mouse");
                    let same_buttons = m2.buttons == ms.buttons;
                    let ok = r.is_ok() && now == b && same_buttons;
                    println!(
                        "== wheel slot {slot}: {} -> {}: {r:?} ボタン 0-10 不変={same_buttons} {}",
                        hexs(&before),
                        hexs(&now),
                        verdict(ok)
                    );
                    all_ok &= ok;
                }
                // --name <名前>: 選択中プロファイルの名前 (UTF-16LE 23 文字まで)
                "--name" => {
                    let i = s.profile.active as usize;
                    let before = s.profile.names.get(i).cloned().unwrap_or_default();
                    let r = d.apply(&Change::ProfileName {
                        index: s.profile.active,
                        name: val.clone(),
                    });
                    let s2 = d.read().expect("read back");
                    let now = s2.profile.names.get(i).cloned().unwrap_or_default();
                    let m2 = s2.mouse.expect("mouse");
                    let same = m2.buttons == ms.buttons && m2.stages == ms.stages;
                    let ok = r.is_ok() && now == val && same;
                    println!(
                        "== name (profile {}) {before:?} -> {now:?}: {r:?} ボタン・DPI 不変={same} {}",
                        i + 1,
                        verdict(ok)
                    );
                    println!("   names: {:?}", s2.profile.names);
                    all_ok &= ok;
                }
                // --polling <Hz>
                "--polling" => {
                    let hz: i64 = val.parse().expect("hz");
                    let r = d.apply(&Change::Setting {
                        id: "polling".into(),
                        value: SettingValue::Choice(hz as _),
                    });
                    let now = d
                        .read()
                        .expect("read back")
                        .settings
                        .get("polling")
                        .cloned();
                    let ok = r.is_ok() && now == Some(SettingValue::Choice(hz as _));
                    println!(
                        "== polling {:?} -> {now:?}: {r:?} {}",
                        s.settings.get("polling"),
                        verdict(ok)
                    );
                    all_ok &= ok;
                }
                other => panic!("不明な引数: {other}"),
            }
            if !all_ok {
                println!("== 不一致が出たので、残りの操作は実行しません");
                return;
            }
            k += 2;
        }
        println!("== すべて一致");
        return;
    }
    println!("G502 X LIGHTSPEED が見つかりません");
}
