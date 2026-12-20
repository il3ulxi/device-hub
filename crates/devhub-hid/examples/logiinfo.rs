//! Logicool ドライバ経路の実機確認 (読み取りのみ) — logitech::open → info → caps → read。
//! `cargo run -p devhub-hid --example logiinfo`
//!
//! G502 X LIGHTSPEED の有線 (046d:c098) と LIGHTSPEED 受信機 (046d:c547) を開く。
//! 書き込みは送らない。最後に `apply` が拒否されること (書き込み無効) も確かめる。

use devhub_core::backend::DeviceDriver;
use devhub_core::model::*;
use devhub_hid::logitech;
use devhub_hid::transport;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

fn main() {
    let api = transport::open().expect("hidapi");
    let mut seen = vec![];
    let targets: Vec<_> = api
        .device_list()
        .filter(|d| {
            d.vendor_id() == 0x046D
                && matches!(d.product_id(), 0xC098 | 0xC547)
                && d.usage_page() == 0xFF00
                && d.usage() == 0x0002
        })
        .filter(|d| {
            let k = d.path().to_owned();
            !seen.contains(&k) && {
                seen.push(k);
                true
            }
        })
        .collect();
    if targets.is_empty() {
        println!("046d:c098 / 046d:c547 の FF00:0002 が見つかりません");
        return;
    }
    for (n, t) in targets.iter().enumerate() {
        let wired = t.product_id() == 0xC098;
        println!(
            "\n# 046d:{:04x} ({})",
            t.product_id(),
            if wired { "有線" } else { "受信機" }
        );
        let dev = match t.open_device(&api) {
            Ok(d) => d,
            Err(e) => {
                println!("  開けません: {e}");
                continue;
            }
        };
        let info = DeviceInfo {
            id: DeviceId(format!("logiinfo:{n}")),
            kind: DeviceKind::Mouse,
            name: "LIGHTSPEED 受信機".into(),
            vendor: "Logicool".into(),
            model: if wired {
                "g502x-lightspeed"
            } else {
                "lightspeed-c547"
            }
            .into(),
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
        let detected = Arc::new(Mutex::new(HashMap::new()));
        let d = match logitech::open(dev, info, None, detected) {
            Ok(d) => d,
            Err(e) => {
                println!("  open 失敗: {e:?}");
                continue;
            }
        };
        let i = d.info();
        println!(
            "== info: name={:?} fw={:?} supported={} asleep={} battery={:?}",
            i.name, i.firmware, i.supported, i.asleep, i.battery
        );
        if !i.supported {
            println!("   オンボードプロファイルを持つマウスではない (または無応答) — ここまで");
            continue;
        }
        let c = d.caps();
        if let Some(m) = &c.mouse {
            println!(
                "== caps: dpi {}–{} step {} stages≤{} buttons={} lighting={} battery={} profiles={:?}",
                m.dpi_min,
                m.dpi_max,
                m.dpi_step,
                m.max_stages,
                m.buttons.len(),
                c.lighting.len(),
                c.battery,
                c.profiles.as_ref().map(|p| p.count)
            );
        }
        for s in &c.settings {
            println!("   setting {s:?}");
        }
        for a in &c.actions {
            println!("   action {:?}", a.id);
        }
        match d.read() {
            Ok(s) => {
                println!(
                    "== profile: active={} names={:?}",
                    s.profile.active, s.profile.names
                );
                if let Some(ms) = &s.mouse {
                    println!("== stages: active={}", ms.active_stage);
                    for (k, st) in ms.stages.iter().enumerate() {
                        println!("   {k}: {}", st.x);
                    }
                    println!("== buttons:");
                    let names = c
                        .mouse
                        .as_ref()
                        .map(|m| m.buttons.clone())
                        .unwrap_or_default();
                    for (k, b) in ms.buttons.iter().enumerate() {
                        let name = names.get(k).map(|n| n.name.as_str()).unwrap_or("?");
                        println!("   {k:2} {name}: {b:?}");
                    }
                }
                println!("== settings:");
                for (k, v) in &s.settings {
                    println!("   {k} = {v:?}");
                }
                println!("== lighting areas in state: {}", s.lighting.len());
            }
            Err(e) => println!("== read 失敗: {e:?}"),
        }
        // --backup: 全セクタの原本を保存する (デバイスへは読み取りだけ・既存は上書きしない)。
        if std::env::args().any(|a| a == "--backup") {
            match d.ensure_backup() {
                Ok((dir, saved, kept)) => {
                    println!(
                        "== backup: 新規 {saved}・保存済み {kept} → {}",
                        dir.display()
                    )
                }
                Err(e) => println!("== backup 失敗: {e:?}"),
            }
        }
        // 書き込みが無効であること: 送信前に拒否される。
        let r = d.apply(&Change::Setting {
            id: "polling".into(),
            value: SettingValue::Choice(1000),
        });
        println!("== apply は拒否されるはず: {r:?}");
        assert!(r.is_err(), "writes must be disabled");
    }
}
