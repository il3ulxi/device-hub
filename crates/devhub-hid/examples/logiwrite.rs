//! Logicool ドライバの書き込み確認 — DPI ステージ 1 つだけを書き換えて読み戻す。
//! `cargo run -p devhub-hid --example logiwrite -- --stage 2 --dpi 1650`
//!
//! G502 X LIGHTSPEED (有線 046d:c098 / 受信機 046d:c547 の先) だけを対象にする。
//! 書く前に原本バックアップがそろっていることを確かめる (無ければ取る)。
//! 送るのは 0x8100 の fn6/fn7/fn8 (選択中プロファイルのセクタ 1 つ) と読み戻しだけで、
//! モードの切替 (setMode) とプロファイルの選び直しは送らない。

use devhub_core::backend::DeviceDriver;
use devhub_core::model::*;
use devhub_hid::logitech;
use devhub_hid::transport;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

fn arg(name: &str) -> Option<u32> {
    let a: Vec<String> = std::env::args().collect();
    a.iter()
        .position(|x| x == name)
        .and_then(|i| a.get(i + 1))
        .and_then(|v| v.parse().ok())
}

fn main() {
    let (Some(stage), Some(dpi)) = (arg("--stage"), arg("--dpi")) else {
        println!("使い方: logiwrite --stage <0 始まりの段> --dpi <値>");
        return;
    };
    let stage = stage as usize;
    logitech::set_writes_enabled(true);
    let api = transport::open().expect("hidapi");
    let mut seen = vec![];
    for t in api.device_list().filter(|d| {
        d.vendor_id() == 0x046D
            && matches!(d.product_id(), 0xC098 | 0xC547)
            && d.usage_page() == 0xFF00
            && d.usage() == 0x0002
    }) {
        if seen.contains(&t.path().to_owned()) {
            continue;
        }
        seen.push(t.path().to_owned());
        let wired = t.product_id() == 0xC098;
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
        if !i.supported || !i.name.contains("G502 X") {
            println!("# 046d:{:04x} {:?} — 対象外", t.product_id(), i.name);
            continue;
        }
        println!("# 046d:{:04x} {:?}", t.product_id(), i.name);
        let (_, saved, kept) = d.ensure_backup().expect("原本バックアップ");
        println!("== backup: 新規 {saved}・保存済み {kept}");

        let s = d.read().expect("read");
        let ms = s.mouse.expect("mouse state");
        let before: Vec<u32> = ms.stages.iter().map(|x| x.x).collect();
        println!("== before: {before:?} active={}", ms.active_stage);
        assert!(stage < before.len(), "段の番号が範囲外");
        let mut stages = ms.stages.clone();
        stages[stage].x = dpi;
        if stages[stage].y.is_some() {
            stages[stage].y = Some(dpi);
        }
        let r = d.apply(&Change::DpiStages {
            stages,
            active: ms.active_stage,
        });
        println!("== apply: {r:?}");
        let s2 = d.read().expect("read back");
        let ms2 = s2.mouse.expect("mouse state");
        let after: Vec<u32> = ms2.stages.iter().map(|x| x.x).collect();
        println!("== after:  {after:?} active={}", ms2.active_stage);
        let mut want = before.clone();
        want[stage] = dpi;
        println!(
            "== 結果: {}",
            if r.is_ok() && after == want && ms2.active_stage == ms.active_stage {
                "一致 (指定した段だけが変わった)"
            } else {
                "不一致"
            }
        );
        return;
    }
    println!("G502 X LIGHTSPEED が見つかりません");
}
