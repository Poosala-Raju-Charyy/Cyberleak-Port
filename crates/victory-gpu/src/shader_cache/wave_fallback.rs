//! Retry identified wave64 compute programs using the native wide-region backend.
//! Both emitters receive the same descriptor layout and write-mark settings.

use super::{HostShader, HwStage, Options, RootType, StaticSampler, UserData};
use std::sync::OnceLock;

const PROGRAMS: [&str; 9] = [
    "488b12f581b37bfc6ba460e24e1fdb0da859b355daa851ba233cb0642117fcaf",
    "5964b734c70b91eb5ab4013c3adf9eeb17ced55745509f3579911f22f3a554e9",
    "660814153af43185df06b9317c830f000ccbcdf2d2ec0b388005bc6faf81dfe1",
    "a1bf269d5b19f025a78e33f29a8d223eed42690a8f4f3d7e996a2bd3e59c5dcd",
    "b2b1ea29bc3987db889c22541b45e86481de5e650efbd1184b32744a7acd1d89",
    "b8f3f7979d6bbc505bb1e74f62f269e1f40826c487b0974f3daddc58524aaa06",
    "e535cfd7baac93b8910936f23496b391345d2ece05e5c4bfddee95cdda705900",
    "eae3498e6553afa8e895ba28f6ff76c76ed7db26e36a3794455b22a18a1a24a6",
    "f8f50ab85e7b10bb4bcca02acb1aab32e5a19cc1b8145a933229edd29e00bc80",
];

pub(super) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED
        .get_or_init(|| std::env::var_os("VICTORY_NINE_WAVE_FALLBACK").is_some_and(|v| v == "1"))
}

pub(super) fn retry(
    container: &[u8],
    profile: (u32, u32),
    options: Options,
    original: String,
) -> Result<HostShader, String> {
    if !options.host_wave32 || !enabled() {
        return Err(original);
    }
    let hash = blake3::hash(container).to_hex();
    if !PROGRAMS.contains(&hash.as_str()) {
        return Err(original);
    }
    let options = wave_shader::emit::Options {
        host_wave32: options.host_wave32,
        view_marks: options.view_marks,
        view_remap: options.view_remap,
    };
    let shader = wave_shader::emit::with_view_heap(profile.0, profile.1, || {
        wave_shader::emit::translate_with(container, options)
    })
    .map_err(|e| format!("{original}; wave-wide retry: {e}"))?;
    if shader.stage != wave_shader::HwStage::Cs {
        return Err(original);
    }
    let user_data = shader
        .user_data
        .into_iter()
        .map(|u| {
            let root = match u.root {
                wave_shader::RootType::Table => RootType::Table,
                wave_shader::RootType::Constants => RootType::Constants,
                _ => {
                    return Err(format!(
                        "unexpected root parameter in wave-wide compute shader {hash}"
                    ));
                }
            };
            Ok(UserData {
                index: u.index,
                slot: u.slot,
                root,
                dword: u.dword,
            })
        })
        .collect::<Result<_, String>>()?;
    let static_samplers = shader
        .static_samplers
        .into_iter()
        .map(|s| StaticSampler {
            filter: s.filter,
            address: s.address,
            mip_lod_bias: s.mip_lod_bias,
            max_anisotropy: s.max_anisotropy,
            comparison: s.comparison,
            border: s.border,
            min_lod: s.min_lod,
            max_lod: s.max_lod,
        })
        .collect();
    tracing::info!(
        hash = &hash[..16],
        "translated compute shader with wave-wide fallback"
    );
    Ok(HostShader {
        stage: HwStage::Cs,
        dxil: shader.dxil,
        user_data,
        samplers: shader.samplers,
        static_samplers,
        root_cbvs: shader.root_cbvs,
        root_srvs: shader.root_srvs,
        root_uavs: shader.root_uavs,
        memory: shader.memory,
        memory_writes: shader.memory_writes,
        view_addresses: shader.view_addresses,
        heap: shader.heap,
        heap_writes: shader.heap_writes,
        view_marks: shader.view_marks,
    })
}
