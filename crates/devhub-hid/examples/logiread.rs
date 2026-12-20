//! Logicool HID++ 2.0 の読み取り専用調査ツール (G502 X LIGHTSPEED の対応準備)。
//!
//! ```text
//! cargo run -p devhub-hid --example logiread -- --list   # 送るコマンドの一覧だけ表示 (HID を開かない)
//! cargo run -p devhub-hid --example logiread             # 実機を調べる
//! ```
//!
//! 送ってよい要求は [`ALLOWED`] の表にあるものだけ。表に無い (feature, function) は
//! `Probe::call` が送信前に拒否するので、set 系・メモリ書き込み・DFU は構造上送れない。
//! 開くのは VID 046D の vendor collection `FF00:0002` (HID++ long report 0x11) だけで、
//! マウス入力そのもののインターフェースには触れない。
//!
//! 出力には 0x0003 getDeviceInfo の unit ID (個体識別子) が含まれる。生の出力は
//! Git 管理外 (`.private-analysis/`) に置き、fixtures や docs に写すときは伏せる。
//!
//! HID++ 会話層の形は fujisha/device-hub の `logiprobe` を参考にした (THIRD_PARTY_NOTICES.md)。

use hidapi::{HidApi, HidDevice};
use std::time::{Duration, Instant};

const VID_LOGITECH: u16 = 0x046D;
const REPORT_LONG: u8 = 0x11;
const LONG_LEN: usize = 20;

/// 送ってよい要求の全部。(feature ID, function 番号, 名前, 引数)。すべて get 系。
const ALLOWED: &[(u16, u8, &str, &str)] = &[
    (0x0000, 0x0, "Root.getFeature", "調べる feature ID (2B)"),
    (0x0000, 0x1, "Root.ping", "エコー用の 1B"),
    (0x0001, 0x0, "FeatureSet.getCount", "なし"),
    (0x0001, 0x1, "FeatureSet.getFeatureId", "feature index (1B)"),
    (0x0003, 0x0, "DeviceFwVersion.getDeviceInfo", "なし"),
    (0x0003, 0x1, "DeviceFwVersion.getFwInfo", "entity 番号 (1B)"),
    (0x0005, 0x0, "DeviceName.getCount", "なし"),
    (
        0x0005,
        0x1,
        "DeviceName.getDeviceName",
        "文字オフセット (1B)",
    ),
    (0x0005, 0x2, "DeviceName.getDeviceType", "なし"),
    (0x1000, 0x0, "BatteryStatus.getBatteryLevelStatus", "なし"),
    (0x1000, 0x1, "BatteryStatus.getBatteryCapability", "なし"),
    (0x1001, 0x0, "BatteryVoltage.getBatteryVoltage", "なし"),
    (0x1004, 0x0, "UnifiedBattery.getCapabilities", "なし"),
    (0x1004, 0x1, "UnifiedBattery.getStatus", "なし"),
    (0x2201, 0x0, "AdjustableDpi.getSensorCount", "なし"),
    (
        0x2201,
        0x1,
        "AdjustableDpi.getSensorDpiList",
        "sensor 番号 (1B)",
    ),
    (
        0x2201,
        0x2,
        "AdjustableDpi.getSensorDpi",
        "sensor 番号 (1B)",
    ),
    (0x8060, 0x0, "ReportRate.getReportRateList", "なし"),
    (0x8060, 0x1, "ReportRate.getReportRate", "なし"),
    (0x8061, 0x1, "ExtendedReportRate.getReportRateList", "なし"),
    (0x8061, 0x2, "ExtendedReportRate.getReportRate", "なし"),
    (0x8100, 0x0, "OnboardProfiles.getDescription", "なし"),
    (0x8100, 0x2, "OnboardProfiles.getMode", "なし"),
    (0x8100, 0x4, "OnboardProfiles.getCurrentProfile", "なし"),
    (
        0x8100,
        0x5,
        "OnboardProfiles.memoryRead",
        "sector (2B) + offset (2B)",
    ),
    (0x8100, 0xB, "OnboardProfiles.getCurrentDpiIndex", "なし"),
    // ---- キーボード (G515 LS TKL)。Solaar が読み取りとして使っている function だけ。
    (0x0007, 0x0, "DeviceFriendlyName.getNameLength", "なし"),
    (0x0007, 0x1, "DeviceFriendlyName.getName", "開始位置 (1B)"),
    (0x4540, 0x0, "KeyboardLayout2.getLayout", "なし"),
    (0x8040, 0x0, "BrightnessControl.getInfo", "なし"),
    (0x8040, 0x1, "BrightnessControl.getBrightness", "なし"),
    (0x8040, 0x3, "BrightnessControl.getIllumination", "なし"),
    (
        0x8071,
        0x0,
        "RgbEffects.getInfo",
        "zone (1B) + effect (1B) + 00",
    ),
    (0x8081, 0x0, "PerKeyLighting.getInfo", "type 00 + page (1B)"),
];

/// 一覧に名前を出すだけの feature (関数は呼ばない)。
const NAMES: &[(u16, &str)] = &[
    (0x0000, "Root"),
    (0x0001, "FeatureSet"),
    (0x0002, "FeatureInfo"),
    (0x0003, "DeviceFwVersion"),
    (0x0005, "DeviceName"),
    (0x0007, "DeviceFriendlyName"),
    (0x0020, "ConfigChange"),
    (0x00C2, "DfuControlSigned"),
    (0x00C3, "DfuControlBolt"),
    (0x00D0, "Dfu"),
    (0x1000, "BatteryStatus"),
    (0x1001, "BatteryVoltage"),
    (0x1004, "UnifiedBattery"),
    (0x1300, "LedControl"),
    (0x1802, "DeviceReset"),
    (0x1805, "OobState"),
    (0x1806, "ConfigurableDeviceProperties"),
    (0x1B04, "ReprogControlsV4"),
    (0x1D4B, "WirelessDeviceStatus"),
    (0x1E00, "EnableHiddenFeatures"),
    (0x2201, "AdjustableDpi"),
    (0x2202, "ExtendedAdjustableDpi"),
    (0x8060, "AdjustableReportRate"),
    (0x8061, "ExtendedAdjustableReportRate"),
    (0x8070, "ColorLedEffects"),
    (0x8071, "RgbEffects"),
    (0x8090, "ModeStatus"),
    (0x8100, "OnboardProfiles"),
    (0x8110, "MouseButtonSpy"),
    (0x0011, "PropertyAccess"),
    (0x1B05, "FullKeyCustomization"),
    (0x1B10, "ControlList"),
    (0x4523, "KeyboardDisableControls"),
    (0x4540, "KeyboardLayout2"),
    (0x8040, "BrightnessControl"),
    (0x8051, "LogiModifiers"),
    (0x8081, "PerKeyLightingV2"),
    (0x8101, "ProfileManagement"),
];

fn fname(id: u16) -> &'static str {
    NAMES
        .iter()
        .find(|(i, _)| *i == id)
        .map(|(_, n)| *n)
        .unwrap_or("?")
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// 中身は `{:?}` で表示するためだけに持つ。
#[derive(Debug)]
#[allow(dead_code)]
enum Fail {
    /// 表に無い要求 — 送っていない。
    NotAllowed(u16, u8),
    /// デバイスがその feature を持たない — 送っていない。
    NoFeature(u16),
    Timeout,
    /// HID++ 2.0 のエラー応答。
    Hidpp(u8),
    Io(String),
}

struct Probe {
    dev: HidDevice,
    index: u8,
    timeout: Duration,
    /// feature ID → index のキャッシュ。
    feats: Vec<(u16, Option<u8>)>,
    /// 要求ごとに 1..=15 で回す software id (0 はデバイス発の通知)。
    /// 遅れて届いた前の要求の応答を、次の要求の応答と取り違えないため。
    sw: u8,
}

impl Probe {
    /// 表にある要求だけを送る。唯一の送信口 [`Probe::raw`] を呼ぶのは、ここと
    /// `feature_index` (Root.getFeature 固定) の 2 か所だけ。
    fn call(&mut self, feature: u16, func: u8, params: &[u8]) -> Result<[u8; 16], Fail> {
        if !ALLOWED.iter().any(|a| a.0 == feature && a.1 == func) {
            return Err(Fail::NotAllowed(feature, func));
        }
        let idx = self.feature_index(feature)?;
        self.raw(idx, func, params)
    }

    fn feature_index(&mut self, feature: u16) -> Result<u8, Fail> {
        if feature == 0x0000 {
            return Ok(0);
        }
        if let Some((_, v)) = self.feats.iter().find(|(f, _)| *f == feature) {
            return v.ok_or(Fail::NoFeature(feature));
        }
        // Root.getFeature (0x0000 fn0) — 表にある get。
        let r = self.raw(0, 0, &feature.to_be_bytes())?;
        let idx = (r[0] != 0).then_some(r[0]);
        self.feats.push((feature, idx));
        idx.ok_or(Fail::NoFeature(feature))
    }

    /// 1 要求を送り、対応する応答 16B を返す。再送はしない (遅れた応答の取り違え防止)。
    fn raw(&mut self, feat_idx: u8, func: u8, params: &[u8]) -> Result<[u8; 16], Fail> {
        let mut buf = [0u8; 64];
        // 前の要求の取り残し・通知を捨てる。
        while let Ok(n) = self.dev.read_timeout(&mut buf, 0) {
            if n == 0 {
                break;
            }
            println!("    .. {}", hex(&buf[..n]));
        }
        let mut msg = [0u8; LONG_LEN];
        msg[0] = REPORT_LONG;
        msg[1] = self.index;
        msg[2] = feat_idx;
        self.sw = self.sw % 15 + 1;
        msg[3] = (func << 4) | self.sw;
        let n = params.len().min(16);
        msg[4..4 + n].copy_from_slice(&params[..n]);
        println!("    >> {}", hex(&msg));
        self.dev.write(&msg).map_err(|e| Fail::Io(e.to_string()))?;
        let deadline = Instant::now() + self.timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                println!("    << (timeout)");
                return Err(Fail::Timeout);
            }
            let n = self
                .dev
                .read_timeout(&mut buf, left.as_millis().max(1) as i32)
                .map_err(|e| Fail::Io(e.to_string()))?;
            if n == 0 {
                continue;
            }
            let b = &buf[..n];
            println!("    << {}", hex(b));
            if n < 7 || b[0] != REPORT_LONG || b[1] != self.index {
                continue;
            }
            if b[2] == 0xFF && b[3] == feat_idx && b[4] == msg[3] {
                return Err(Fail::Hidpp(b[5]));
            }
            if b[2] == feat_idx && b[3] == msg[3] {
                let mut p = [0u8; 16];
                let m = (n - 4).min(16);
                p[..m].copy_from_slice(&b[4..4 + m]);
                return Ok(p);
            }
        }
    }

    /// セクタ全体を 16B ずつ読む (末尾は size-16 から重ねて読む)。
    fn read_sector(&mut self, sector: u16, size: usize) -> Result<Vec<u8>, Fail> {
        let mut out = vec![0u8; size];
        let mut off = 0usize;
        while off < size {
            let at = off.min(size.saturating_sub(16));
            let s = sector.to_be_bytes();
            let o = (at as u16).to_be_bytes();
            let r = self.call(0x8100, 0x5, &[s[0], s[1], o[0], o[1]])?;
            let take = (size - at).min(16);
            out[at..at + take].copy_from_slice(&r[..take]);
            off = at + 16;
        }
        Ok(out)
    }
}

/// CRC-CCITT (init 0xFFFF, poly 0x1021)。セクタ末尾 2B (BE) と比べるだけで、書き込みには使わない。
fn crc_ccitt(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn show<T: std::fmt::Debug>(label: &str, r: &Result<[u8; 16], T>) {
    match r {
        Ok(p) => println!("  {label}: {}", hex(p)),
        Err(e) => println!("  {label}: {e:?}"),
    }
}

fn main() {
    if std::env::args().any(|a| a == "--list") {
        println!("送る HID++ 要求 (これ以外は送信前に拒否する):");
        for (f, func, name, params) in ALLOWED {
            println!("  feature {f:#06x}  function {func:#x}  {name}  引数: {params}");
        }
        return;
    }

    let args: Vec<String> = std::env::args().collect();
    let only = args
        .iter()
        .position(|a| a == "--only")
        .and_then(|i| args.get(i + 1).cloned());
    let api = HidApi::new().expect("hidapi");
    println!("# Logicool (046d) の HID インターフェース");
    for d in api.device_list().filter(|d| d.vendor_id() == VID_LOGITECH) {
        println!(
            "  {:04x}:{:04x} if={} up={:04x} u={:04x} {:?}",
            d.vendor_id(),
            d.product_id(),
            d.interface_number(),
            d.usage_page(),
            d.usage(),
            d.product_string()
        );
    }

    // 開くのは FF00:0002 (HID++ long) だけ。
    let targets: Vec<_> = api
        .device_list()
        .filter(|d| {
            d.vendor_id() == VID_LOGITECH && d.usage_page() == 0xFF00 && d.usage() == 0x0002
        })
        .collect();
    // hidapi は同じ collection を 2 回列挙することがある — パスで重複を除く。
    let mut seen = vec![];
    let targets: Vec<_> = targets
        .into_iter()
        .filter(|d| {
            let k = d.path().to_owned();
            !seen.contains(&k) && {
                seen.push(k);
                true
            }
        })
        .collect();
    if targets.is_empty() {
        println!("\nHID++ long collection (046d / FF00:0002) が見つかりません");
        return;
    }
    for t in targets {
        println!(
            "\n# ==== {:04x}:{:04x} {:?} path={:?} ====",
            t.vendor_id(),
            t.product_id(),
            t.product_string(),
            t.path()
        );
        let dev = match t.open_device(&api) {
            Ok(d) => d,
            Err(e) => {
                println!("  開けません: {e}");
                continue;
            }
        };
        let mut p = Probe {
            dev,
            index: 0xFF,
            timeout: Duration::from_millis(2500),
            feats: vec![],
            sw: 0,
        };
        // 有線直結は 0xFF、受信機の先は 1..6。応答した index をすべて調べる。
        let mut alive = vec![];
        for index in [0xFFu8, 1, 2, 3, 4, 5, 6] {
            p.index = index;
            p.feats.clear();
            println!("  ping index {index:#04x}");
            if let Ok(r) = p.call(0x0000, 0x1, &[0, 0, 0x5A]) {
                println!("  -> HID++ {}.{} (echo {:#04x})", r[0], r[1], r[2]);
                alive.push(index);
            }
        }
        if alive.is_empty() {
            println!("  どの index も応答なし (無線ならマウスを動かして起こしてから再実行)");
        }
        for index in alive {
            p.index = index;
            p.feats.clear();
            p.timeout = Duration::from_millis(3000);
            println!("\n## device index {index:#04x}");
            // --only <名前の一部>: 名前が合わないデバイスは名前を読むだけで止める。
            if let Some(want) = &only {
                let name = read_name(&mut p);
                if !name.contains(want.as_str()) {
                    println!("  name: {name:?} — --only {want:?} に合わないので調べない");
                    continue;
                }
            }
            dump_device(&mut p);
        }
    }
}

/// 0x0005 DeviceName (getCount → getDeviceName)。読めなければ空文字。
fn read_name(p: &mut Probe) -> String {
    let Ok(r) = p.call(0x0005, 0x0, &[]) else {
        return String::new();
    };
    let len = (r[0] as usize).min(64);
    let mut s = vec![];
    while s.len() < len {
        let Ok(c) = p.call(0x0005, 0x1, &[s.len() as u8]) else {
            break;
        };
        let take = (len - s.len()).min(16);
        s.extend_from_slice(&c[..take]);
    }
    String::from_utf8_lossy(&s).into_owned()
}

fn dump_device(p: &mut Probe) {
    // ---- feature 一覧
    println!("\n### features");
    let mut ids = vec![];
    match p.call(0x0001, 0x0, &[]) {
        Ok(r) => {
            for i in 0..=r[0] {
                if let Ok(f) = p.call(0x0001, 0x1, &[i]) {
                    let id = u16::from_be_bytes([f[0], f[1]]);
                    ids.push((i, id, f[2], f[3]));
                }
            }
        }
        Err(e) => println!("  FeatureSet.getCount: {e:?}"),
    }
    for (i, id, ty, ver) in &ids {
        println!("  [{i:2}] {id:#06x} type={ty:#04x} v{ver} {}", fname(*id));
    }

    // ---- 名前・FW
    println!("\n### name / firmware");
    println!("  name: {:?}", read_name(p));
    show("device type", &p.call(0x0005, 0x2, &[]));
    let info = p.call(0x0003, 0x0, &[]);
    show("device info", &info);
    if let Ok(r) = info {
        for e in 0..r[0].min(8) {
            show(&format!("fw entity {e}"), &p.call(0x0003, 0x1, &[e]));
        }
    }

    // ---- 電池
    println!("\n### battery");
    show("0x1000 level status", &p.call(0x1000, 0x0, &[]));
    show("0x1000 capability", &p.call(0x1000, 0x1, &[]));
    show("0x1001 voltage", &p.call(0x1001, 0x0, &[]));
    show("0x1004 capabilities", &p.call(0x1004, 0x0, &[]));
    show("0x1004 status", &p.call(0x1004, 0x1, &[]));

    // ---- DPI / レポートレート
    println!("\n### dpi / report rate");
    show("0x2201 sensor count", &p.call(0x2201, 0x0, &[]));
    show("0x2201 dpi list", &p.call(0x2201, 0x1, &[0]));
    show("0x2201 dpi", &p.call(0x2201, 0x2, &[0]));
    show("0x8060 rate list", &p.call(0x8060, 0x0, &[]));
    show("0x8060 rate", &p.call(0x8060, 0x1, &[]));
    show("0x8061 rate list", &p.call(0x8061, 0x1, &[]));
    show("0x8061 rate", &p.call(0x8061, 0x2, &[]));

    // ---- キーボードの照明など (feature が無い機種は NoFeature になるだけ)
    println!("\n### keyboard");
    if let Ok(r) = p.call(0x0007, 0x0, &[]) {
        println!("  0x0007 name length: {}", hex(&r));
        let len = r[0] as usize;
        let mut name = vec![];
        while name.len() < len {
            match p.call(0x0007, 0x1, &[name.len() as u8]) {
                Ok(f) => {
                    let n = (len - name.len()).min(15);
                    name.extend_from_slice(&f[1..1 + n]);
                }
                Err(_) => break,
            }
        }
        println!(
            "  0x0007 friendly name: {:?}",
            String::from_utf8_lossy(&name)
        );
    }
    show("0x4540 layout", &p.call(0x4540, 0x0, &[]));
    let bri = p.call(0x8040, 0x0, &[]);
    show("0x8040 info", &bri);
    if let Ok(r) = bri {
        show("0x8040 brightness", &p.call(0x8040, 0x1, &[]));
        if r[3] & 0x04 != 0 {
            show("0x8040 illumination", &p.call(0x8040, 0x3, &[]));
        }
    }
    let rgb = p.call(0x8071, 0x0, &[0xFF, 0xFF, 0x00]);
    show("0x8071 info", &rgb);
    if let Ok(r) = rgb {
        for z in 0..r[2].min(8) {
            let zi = p.call(0x8071, 0x0, &[z, 0xFF, 0x00]);
            show(&format!("0x8071 zone {z}"), &zi);
            if let Ok(zi) = zi {
                for e in 0..zi[3].min(16) {
                    show(
                        &format!("0x8071 zone {z} effect {e}"),
                        &p.call(0x8071, 0x0, &[z, e, 0x00]),
                    );
                }
            }
        }
    }
    for page in 0..3u8 {
        show(
            &format!("0x8081 keys page {page}"),
            &p.call(0x8081, 0x0, &[0x00, page]),
        );
    }

    // ---- オンボードプロファイル
    println!("\n### 0x8100 onboard profiles");
    let desc = match p.call(0x8100, 0x0, &[]) {
        Ok(r) => r,
        Err(e) => {
            println!("  getDescription: {e:?}");
            return;
        }
    };
    let (profiles, oob, buttons, sectors) = (desc[3], desc[4], desc[5], desc[6]);
    let size = u16::from_be_bytes([desc[7], desc[8]]) as usize;
    println!("  description raw: {}", hex(&desc));
    println!(
        "  memory_model={} profile_format={} macro_format={} profiles={profiles} oob={oob} \
         buttons={buttons} sectors={sectors} sector_size={size}",
        desc[0], desc[1], desc[2]
    );
    show("mode (1=onboard 2=host)", &p.call(0x8100, 0x2, &[]));
    show("current profile", &p.call(0x8100, 0x4, &[]));
    show("current dpi index", &p.call(0x8100, 0xB, &[]));
    if !(16..=0x1000).contains(&size) {
        println!("  sector_size が想定外なのでセクタは読まない");
        return;
    }
    // ユーザー領域 (ディレクトリ 0 + 全セクタ) と ROM プロファイル。
    let user = 0..sectors.max(profiles + 1) as u16;
    let rom = (1..=oob.max(1) as u16).map(|i| 0x0100 + i);
    for sector in user.chain(rom) {
        match p.read_sector(sector, size) {
            Ok(data) => {
                let n = data.len() - 2;
                let ok = crc_ccitt(&data[..n]) == u16::from_be_bytes([data[n], data[n + 1]]);
                println!("\n  sector {sector:#06x} ({size} B) crc_ok={ok}");
                for (i, c) in data.chunks(16).enumerate() {
                    println!("  {:04x}: {}", i * 16, hex(c));
                }
            }
            Err(e) => println!("\n  sector {sector:#06x}: {e:?}"),
        }
    }
}
