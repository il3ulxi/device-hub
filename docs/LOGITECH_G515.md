# Logicool G515 LS TKL — 実機調査の記録

2026-12-20 に実機 1 台を **読み取り専用** で調べた結果。書き込みは一切していない。
設定の変更は未実装 (Device HUB では名前・FW・電池だけ表示される)。

## 識別

| 項目 | 値 |
|---|---|
| 接続 | LIGHTSPEED 受信機 046D:C547 (G502 X LIGHTSPEED の受信機と同じ PID)、device index 1 |
| HID インターフェース | usage page FF00 / usage 0002 (HID++ long、20 B) |
| 名前 (0x0005 / 0x0007) | `G515 LS TKL` |
| 種類 (0x0005 fn2) | 0 (キーボード) |
| FW | `MPK 25.02.B0013` |
| 電池 (0x1004) | 78–79% |

## feature 一覧 (受信機経由)

0x0003 DeviceFwVersion、0x0005 DeviceName、0x1D4B、0x0020、0x0007 DeviceFriendlyName、0x0011 PropertyAccess、
0x1004 UnifiedBattery、0x8071 RgbEffects、0x8081 PerKeyLightingV2、0x1B10 ControlList、
0x4523 KeyboardDisableControls、0x4540 KeyboardLayout2、0x8040 BrightnessControl、0x8101 ProfileManagement、
0x1B05 FullKeyCustomization、0x8051 LogiModifiers、0x00D0 Dfu (触らない)、ほか 0x18xx / 0x1Exx の隠し feature。

マウス用の 0x8100 OnboardProfiles は **無い**。

## 読めた値

| 要求 | 応答 (先頭) | 読み方 |
|---|---|---|
| 0x4540 fn0 | `0a` | 配列コード 0x0A (意味は未確認) |
| 0x8040 fn0 | `00 64 05 03 00 00` | 明るさ 最大 100・段数 5・caps 0x03 (オン/オフ切替のビット 0x04 は無し)・最小 0 |
| 0x8040 fn1 | `00 64` | 現在の明るさ 100 |
| 0x8071 fn0 (FF FF 00) | `ff 00 01 00 63 00 26 06` | ゾーン 1 つ |
| 0x8071 fn0 (00 FF 00) | `00 00 00 01 06` | ゾーン 0: 効果 1 つ |
| 0x8071 fn0 (00 00 00) | すべて 00 | 効果 0 |
| 0x8081 fn0 (00 00) | `00 00 ff ff ff ff ff ff ff ff ff ff 00 00 fe ff` | 色を変えられるキーのビットマップ (1 ページ目) |
| 0x8081 fn0 (00 01) | `00 01 00 …` | 2 ページ目 (該当なし) |
| 0x8081 fn0 (00 02) | `00 02 00 00 00 40 00 …` | 3 ページ目 |

function 番号は Solaar (`settings_templates.py` / `hidpp20.py`) が読み取りとして使っているものだけを送った。

## 送っていないもの (理由)

- **0x1B05 / 0x1B10 (キー割り当て)、0x8101 (プロファイル管理)、0x8051、0x4523、0x0011**: どの function が
  読み取りかを示す公開資料が見つからなかった。番号を推測して送ると書き込みになるおそれがあるので送っていない。
- **0x8071 の fn3 / fn5**: 同じ番号が読み取りと書き込みの両方に使われる (引数で分かれる) ので外した。
- **0x8081 の fn1 / fn5 / fn6 / fn7**: すべて書き込み。本体から色を読み戻す function は無い。

## 設定を実装するときの見通し

- 明るさ (0x8040): 読み書きとも資料があり、読み戻し照合ができる。
- キーごとの色 (0x8081): 書き込みのみで読み戻し照合ができない。
- キー割り当て: 資料が無く、G HUB の通信を記録して解析しない限り進められない。