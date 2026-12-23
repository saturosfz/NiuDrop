// SPDX-License-Identifier: GPL-2.0-only
// Derived from NekoDrop (https://github.com/zheznanohana/nekodrop), GPL-2.0-only; adapted for NiuDrop.
fn main() -> std::process::ExitCode {
    niudrop_xiaomi::run_from_args(std::env::args().skip(1).collect())
}
