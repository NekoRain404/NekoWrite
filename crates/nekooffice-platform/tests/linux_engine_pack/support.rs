use std::ffi::OsStr;
use std::fs;
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use nekooffice_engine_pack::{
    AbiContract, AbiId, AbiVersion, BuildId, BuildTime, CapabilityId, CompatibilityQuery,
    DiscoveryRequest, EngineId, EnginePackManifest, ManifestParts, ResourceEntry, ResourceId,
    ResourceKind, ResourcePath, ResourceProbeRequest, Sha256Digest, SourceCommit, TargetId,
    VersionToken,
};
use rustix::fs::{CWD, Mode, OFlags, mkfifoat, open};
use sha2::{Digest, Sha256};

static NEXT: AtomicU64 = AtomicU64::new(0);

pub struct Fixture {
    pub root: PathBuf,
}

impl Fixture {
    pub fn new(name: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let root = base.join(format!(
            "nko-engine-pack-{name}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create fixture root");
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).expect("root mode");
        Self { root }
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    pub fn write(&self, rel: &str, bytes: &[u8]) {
        let path = self.path(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(path, bytes).expect("write fixture file");
    }

    pub fn root_os(&self) -> &OsStr {
        self.root.as_os_str()
    }

    pub fn root_fd(&self) -> OwnedFd {
        open(
            &self.root,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .expect("open fixture root fd")
    }

    pub fn fifo(&self, rel: &str) {
        let path = self.path(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        mkfifoat(CWD, &path, Mode::RUSR | Mode::WUSR).expect("create fifo");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.root, fs::Permissions::from_mode(0o700));
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn engine(id: &str) -> EngineId {
    EngineId::parse(id).expect("engine id")
}

pub fn rel(path: &str) -> ResourcePath {
    ResourcePath::parse(path).expect("resource path")
}

pub fn sha_digest(bytes: &[u8]) -> Sha256Digest {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest: [u8; 32] = hasher.finalize().into();
    Sha256Digest::from_bytes(digest)
}

pub fn entry(id: &str, path: &str, size: u64, digest: Sha256Digest) -> ResourceEntry {
    ResourceEntry::new(
        ResourceId::parse(id).expect("resource id"),
        ResourceKind::Data,
        rel(path),
        size,
        digest,
    )
}

pub fn entry_for(id: &str, path: &str, bytes: &[u8]) -> ResourceEntry {
    entry(id, path, bytes.len() as u64, sha_digest(bytes))
}

pub fn manifest_with(resources: Vec<ResourceEntry>) -> EnginePackManifest {
    EnginePackManifest::new(ManifestParts::new(
        engine("fixture-engine"),
        VersionToken::parse("7.0.0-fixture").expect("version"),
        BuildId::parse("fixture-build-7").expect("build id"),
        SourceCommit::parse("0123456789abcdef0123456789abcdef01234567").expect("commit"),
        BuildTime::parse("2026-01-02T03:04:05Z").expect("time"),
        vec![],
        TargetId::parse("fixture-target").expect("target"),
        vec![AbiContract::new(
            AbiId::parse("fixture-abi").expect("abi id"),
            AbiVersion::new(7).expect("abi version"),
        )],
        vec![CapabilityId::parse("fixture.capability").expect("capability")],
        resources,
    ))
    .expect("manifest")
}

pub fn matching_query() -> CompatibilityQuery {
    CompatibilityQuery::new(
        engine("fixture-engine"),
        TargetId::parse("fixture-target").expect("target"),
        vec![AbiContract::new(
            AbiId::parse("fixture-abi").expect("abi id"),
            AbiVersion::new(7).expect("abi version"),
        )],
        vec![CapabilityId::parse("fixture.capability").expect("capability")],
    )
    .expect("query")
}

pub fn discover_request(engine_id: &str) -> DiscoveryRequest {
    DiscoveryRequest::new(engine(engine_id))
}

pub fn probe_request(engine_id: &str, resource: ResourceEntry) -> ResourceProbeRequest {
    ResourceProbeRequest::new(engine(engine_id), resource)
}
