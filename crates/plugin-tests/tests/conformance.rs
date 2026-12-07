//! `plugins/*` のすべてに一律にかける適合検査。プラグインを足すと、テストを書かなくても検査の対象になる。
//!
//! 1. マニフェストが本体の読み込みを通り、名前・版・同梱物が実体と合っていること
//! 2. `capabilities.hooks` に書いたフックを、`plugin.wasm` が export していること
//! 3. `plugin.wasm` が使うホスト関数（通信・保存）と、`capabilities` の宣言が一致すること
//! 4. `settings`・`blocks` などの宣言が本体の検査を通ること
//! 6. `plugin.wasm` のサイズと `resource_limits` が範囲に収まること
//! 7. 宣言していないフックを、ホストが拒否すること

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use aegis_core::{
    LocalizedText, PluginManifest, PluginResourceLimits, TranslateRequest, PLUGIN_ABI_VERSION,
};
use aegis_runtime::{AegisPlugin, WasmEngine, WasmPluginInstance};

/// `plugin.wasm` の大きさの上限（今の最大は約 570 KB。ストアの ZIP とサーバーの起動時間のため）
const MAX_WASM_BYTES: usize = 1024 * 1024;
/// ホストが持つインスタンスのプールの `pool_max_memory_mb` の既定
const MAX_MEMORY_MB: u32 = 64;
/// 1 回のフックの実行時間の上限として許す値（ミリ秒）。通信するプラグインでも 1 分あれば足りる
const MAX_TIMEOUT_MS: u64 = 60_000;

struct Plugin {
    name: String,
    dir: PathBuf,
    manifest: PluginManifest,
    wasm: Vec<u8>,
}

fn plugins() -> Vec<Plugin> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    let found: Vec<Plugin> = dirs
        .into_iter()
        .map(|dir| {
            let name = dir.file_name().unwrap().to_string_lossy().to_string();
            let json = std::fs::read_to_string(dir.join("plugin.manifest.json"))
                .unwrap_or_else(|e| panic!("{}: plugin.manifest.json: {}", name, e));
            let manifest =
                PluginManifest::from_json_with_defaults(&json, &PluginResourceLimits::default())
                    .unwrap_or_else(|e| panic!("{}: the manifest is not accepted: {}", name, e));
            let wasm = std::fs::read(dir.join(&manifest.entrypoint)).unwrap_or_else(|e| {
                panic!("{}: {} is not built: {}", name, manifest.entrypoint, e)
            });
            Plugin {
                name,
                dir,
                manifest,
                wasm,
            }
        })
        .collect();
    assert!(found.len() >= 20, "plugins/* is not found");
    found
}

/// `(import の module, name)` の一覧と export の名前
fn wasm_interface(wasm: &[u8]) -> (BTreeSet<(String, String)>, BTreeSet<String>) {
    use wasmparser::{Parser, Payload};
    let mut imports = BTreeSet::new();
    let mut exports = BTreeSet::new();
    for payload in Parser::new(0).parse_all(wasm) {
        match payload.expect("plugin.wasm is not a valid module") {
            Payload::ImportSection(reader) => {
                for import in reader.into_imports() {
                    let import = import.unwrap();
                    imports.insert((import.module.to_string(), import.name.to_string()));
                }
            }
            Payload::ExportSection(reader) => {
                for export in reader {
                    exports.insert(export.unwrap().name.to_string());
                }
            }
            _ => {}
        }
    }
    (imports, exports)
}

/// フックの名前（`on-before-save`）に対応する export の名前（`on_before_save`）
fn export_of(hook: &str) -> String {
    hook.replace('-', "_")
}

/// 検査の違反を集めて、まとめて失敗にする（1 つ直すたびに次が出る、をなくす）
#[derive(Default)]
struct Violations(Vec<String>);

impl Violations {
    fn check(&mut self, plugin: &Plugin, ok: bool, message: impl FnOnce() -> String) {
        if !ok {
            self.0.push(format!("{}: {}", plugin.name, message()));
        }
    }
    fn finish(self) {
        assert!(self.0.is_empty(), "\n{}\n", self.0.join("\n"));
    }
}

/// `## 0.3.1 (...)` と `## [0.3.1](...)` のどちらからも版を取り出す
fn changelog_version(text: &str) -> Option<String> {
    let heading = text.lines().find_map(|l| l.strip_prefix("## "))?;
    let heading = heading.trim_start_matches('[');
    Some(heading.split([']', ' ', '(']).next()?.to_string())
}

fn cargo_version(toml: &str) -> Option<String> {
    toml.lines()
        .find_map(|l| l.strip_prefix("version"))
        .and_then(|l| l.split('"').nth(1))
        .map(str::to_string)
}

/// 1. マニフェストと同梱物
#[test]
fn test_every_plugin_manifest_matches_what_ships() {
    let mut v = Violations::default();
    for p in plugins() {
        let m = &p.manifest;
        v.check(&p, aegis_core::is_valid_plugin_name(&m.name), || {
            format!("\"{}\" is not a valid plugin name", m.name)
        });
        v.check(&p, m.name == p.name, || {
            format!("name \"{}\" differs from the directory", m.name)
        });
        v.check(&p, m.entrypoint == "plugin.wasm", || {
            format!("entrypoint is \"{}\", not plugin.wasm", m.entrypoint)
        });
        v.check(
            &p,
            m.abi_version == Some(PLUGIN_ABI_VERSION) || m.abi_version == Some(1),
            || {
                format!(
                    "abi_version {:?} is not one the host accepts",
                    m.abi_version
                )
            },
        );
        v.check(
            &p,
            m.display_name
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            || "display_name is empty".to_string(),
        );
        v.check(&p, !m.description.trim().is_empty(), || {
            "description is empty".to_string()
        });
        v.check(&p, m.author.is_some(), || "author is missing".to_string());
        v.check(
            &p,
            m.license.as_deref().is_some_and(|s| !s.is_empty()),
            || "license is missing".to_string(),
        );
        v.check(&p, !m.tags.is_empty(), || "tags is empty".to_string());
        v.check(&p, m.min_aegis_version.is_some(), || {
            "min_aegis_version is missing".to_string()
        });

        let cargo = std::fs::read_to_string(p.dir.join("Cargo.toml")).unwrap_or_default();
        v.check(
            &p,
            cargo_version(&cargo).as_deref() == Some(m.version.as_str()),
            || {
                format!(
                    "Cargo.toml version {:?} differs from the manifest {}",
                    cargo_version(&cargo),
                    m.version
                )
            },
        );
        let changelog = std::fs::read_to_string(p.dir.join("CHANGELOG.md")).unwrap_or_default();
        v.check(
            &p,
            changelog_version(&changelog).as_deref() == Some(m.version.as_str()),
            || {
                format!(
                    "the top of CHANGELOG.md is {:?}, not {}",
                    changelog_version(&changelog),
                    m.version
                )
            },
        );
        v.check(&p, p.dir.join("src").is_dir(), || {
            "src/ is missing".to_string()
        });
    }
    v.finish();
}

/// 宣言したフックは、`plugin.wasm` が export している（2）。`register_plugin!` はフックの export を
/// すべて作る（実装していないフックは何もしない）ので、export の側から実装を知ることはできない。
/// 見つけられるのは、フック名の綴りの誤りと、宣言に対して古い SDK でビルドした `plugin.wasm`
#[test]
fn test_declared_hooks_are_exported_by_the_wasm() {
    let mut v = Violations::default();
    for p in plugins() {
        let (_, exports) = wasm_interface(&p.wasm);
        let hooks = &p.manifest.capabilities.hooks;
        let unique: BTreeSet<&String> = hooks.iter().collect();
        v.check(&p, unique.len() == hooks.len(), || {
            "a hook is declared twice".to_string()
        });
        for hook in hooks {
            v.check(&p, exports.contains(&export_of(hook)), || {
                format!(
                    "hook \"{}\" is declared, but plugin.wasm does not export {}",
                    hook,
                    export_of(hook)
                )
            });
        }
        v.check(
            &p,
            exports.contains("memory") && exports.contains("allocate"),
            || "memory / allocate is not exported".to_string(),
        );
    }
    v.finish();
}

/// 3. 使うホスト関数と、宣言した権限が一致する
#[test]
fn test_host_functions_match_the_declared_capabilities() {
    let mut v = Violations::default();
    for p in plugins() {
        let (imports, _) = wasm_interface(&p.wasm);
        let host: BTreeSet<&str> = imports
            .iter()
            .filter(|(module, _)| module == "host")
            .map(|(_, name)| name.as_str())
            .collect();
        let others: Vec<_> = imports
            .iter()
            .filter(|(module, _)| module != "host")
            .collect();
        v.check(&p, others.is_empty(), || {
            format!("imports outside the host module: {:?}", others)
        });

        let caps = &p.manifest.capabilities;
        let uses_http = host.contains("http_fetch");
        v.check(&p, uses_http == caps.network.is_some(), || {
            format!(
                "uses http_fetch: {}, but capabilities.network is {}",
                uses_http,
                if caps.network.is_some() {
                    "declared"
                } else {
                    "missing"
                }
            )
        });
        if let Some(network) = &caps.network {
            // 宣言のドメインは、ホスト名だけ（スキーム・パス・ワイルドカードなし）
            for domain in &network.allowed_domains {
                v.check(&p, aegis_core::is_valid_frame_domain(domain), || {
                    format!(
                        "allowed_domains has \"{}\", which is not a host name",
                        domain
                    )
                });
            }
        }
        let uses_kv = host.contains("kv_get") || host.contains("kv_set");
        v.check(&p, uses_kv == caps.storage.is_some(), || {
            format!(
                "uses kv: {}, but capabilities.storage is {}",
                uses_kv,
                if caps.storage.is_some() {
                    "declared"
                } else {
                    "missing"
                }
            )
        });
    }
    v.finish();
}

/// 4. 設定・ブロックなどの宣言が、本体の検査を通る
#[test]
fn test_declarations_pass_the_host_validation() {
    let mut v = Violations::default();
    for p in plugins() {
        let m = &p.manifest;
        for (what, result) in [
            ("settings", m.validate_settings()),
            ("blocks", m.validate_blocks()),
            ("csp", m.validate_csp()),
            ("render_page", m.validate_render_page()),
        ] {
            v.check(&p, result.is_ok(), || {
                format!("{} are rejected: {}", what, result.clone().unwrap_err())
            });
        }
        // Admin Studio は、言語 → 英語 → 最初のもの、の順に名前を選ぶ。英語が無いと、英語の画面で別の言語が出る
        for setting in &m.settings {
            let has_english = match &setting.label {
                LocalizedText::Plain(s) => !s.trim().is_empty(),
                LocalizedText::Localized(map) => {
                    map.get("en").is_some_and(|s| !s.trim().is_empty())
                }
            };
            v.check(&p, has_english, || {
                format!(
                    "the label of setting \"{}\" has no English text",
                    setting.key
                )
            });
        }
        let mut keys = BTreeSet::new();
        for setting in &m.settings {
            v.check(&p, keys.insert(setting.key.clone()), || {
                format!("setting \"{}\" is declared twice", setting.key)
            });
        }
    }
    v.finish();
}

/// 6. `plugin.wasm` の大きさと、リソースの上限
#[test]
fn test_wasm_size_and_resource_limits_are_in_range() {
    let mut v = Violations::default();
    for p in plugins() {
        v.check(&p, p.wasm.len() <= MAX_WASM_BYTES, || {
            format!(
                "plugin.wasm is {} bytes (limit {})",
                p.wasm.len(),
                MAX_WASM_BYTES
            )
        });
        let limits = &p.manifest.resource_limits;
        // Rust の wasm32 は初期メモリだけで約 1.1 MiB を使うので、2 以上にする
        v.check(
            &p,
            (2..=MAX_MEMORY_MB).contains(&limits.max_memory_mb),
            || {
                format!(
                    "max_memory_mb {} is outside 2..={}",
                    limits.max_memory_mb, MAX_MEMORY_MB
                )
            },
        );
        v.check(
            &p,
            (50..=MAX_TIMEOUT_MS).contains(&limits.execution_timeout_ms),
            || {
                format!(
                    "execution_timeout_ms {} is outside 50..={}",
                    limits.execution_timeout_ms, MAX_TIMEOUT_MS
                )
            },
        );
        v.check(&p, limits.max_fuel_units > 0, || {
            "max_fuel_units is 0".to_string()
        });
        // 通信しないプラグインに長い実行時間は要らない
        if p.manifest.capabilities.network.is_none() {
            v.check(&p, limits.execution_timeout_ms <= 10_000, || {
                format!(
                    "execution_timeout_ms {} is long for a plugin that does not use the network",
                    limits.execution_timeout_ms
                )
            });
        }
    }
    v.finish();
}

/// 7. 宣言していないフックは、ホストが呼ぶ前に拒否する
#[tokio::test]
async fn test_hooks_that_are_not_declared_are_refused_by_the_host() {
    let engine = WasmEngine::new().unwrap();
    let mut v = Violations::default();
    for p in plugins() {
        if p.manifest
            .capabilities
            .hooks
            .iter()
            .any(|h| h == "translate")
        {
            continue;
        }
        let instance = WasmPluginInstance::from_bytes(
            engine.clone(),
            p.manifest.clone(),
            &p.wasm,
            Arc::new(Mutex::new(HashMap::new())),
        )
        .unwrap_or_else(|e| panic!("{}: {}", p.name, e));
        let result = instance
            .translate(TranslateRequest {
                source_locale: "en".to_string(),
                target_locale: "ja".to_string(),
                segments: vec![],
            })
            .await;
        v.check(&p, matches!(&result, Err(e) if e.permanent), || {
            format!(
                "translate is not declared, but the host answered {:?}",
                result
            )
        });
    }
    v.finish();
}
