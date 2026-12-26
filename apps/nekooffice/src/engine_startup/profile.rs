//! Provisional slice-local engine startup compatibility profile.

use nekooffice_engine_pack::{
    AbiContract, AbiId, AbiVersion, CompatibilityQuery, EngineId, ResourcePath, TargetId,
};
use nekooffice_localization::MessageId;

use super::model::{EngineStartupPlanError, EngineStartupTarget};

const OFFICE_ENGINE_ID: &str = "office";
const OFFICE_MANIFEST: &str = "share/nekooffice/engine.json";
const TEX_ENGINE_ID: &str = "tex";
const TEX_MANIFEST: &str = "share/nekooffice/tex/tex.json";
const SLICE_TARGET_ID: &str = "linux-x86_64";
const OFFICE_ABI_ID: &str = "office-abi";
const TEX_ABI_ID: &str = "tex-abi";
const SLICE_ABI_VERSION: u32 = 1;

pub(crate) fn slice_targets() -> Result<Vec<EngineStartupTarget>, EngineStartupPlanError> {
    let target_id = TargetId::parse(SLICE_TARGET_ID).expect("static slice target id");
    let office_engine = EngineId::parse(OFFICE_ENGINE_ID).expect("static office engine id");
    let tex_engine = EngineId::parse(TEX_ENGINE_ID).expect("static tex engine id");
    let office_abi = AbiContract::new(
        AbiId::parse(OFFICE_ABI_ID).expect("static office abi id"),
        AbiVersion::new(SLICE_ABI_VERSION).expect("static slice abi version"),
    );
    let tex_abi = AbiContract::new(
        AbiId::parse(TEX_ABI_ID).expect("static tex abi id"),
        AbiVersion::new(SLICE_ABI_VERSION).expect("static slice abi version"),
    );
    let office_query = CompatibilityQuery::new(
        office_engine.clone(),
        target_id.clone(),
        vec![office_abi],
        vec![],
    )?;
    let tex_query = CompatibilityQuery::new(tex_engine.clone(), target_id, vec![tex_abi], vec![])?;
    Ok(vec![
        EngineStartupTarget::new(
            office_engine,
            ResourcePath::parse(OFFICE_MANIFEST).expect("static office manifest path"),
            MessageId::EngineStatusOffice,
            office_query,
        )?,
        EngineStartupTarget::new(
            tex_engine,
            ResourcePath::parse(TEX_MANIFEST).expect("static tex manifest path"),
            MessageId::EngineStatusTex,
            tex_query,
        )?,
    ])
}
