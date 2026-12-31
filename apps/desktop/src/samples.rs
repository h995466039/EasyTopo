use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

pub const SAMPLES_ENV: &str = "EASYTOPO_SAMPLES_DIR";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SampleId {
    CampusWorkbench,
    BranchSecurity,
    EvpnDatacenter,
    ProviderMplsWan,
    SpineLeafDatacenter,
    CoreAccessComposites,
}

impl SampleId {
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::CampusWorkbench => "campus-workbench.topo.json",
            Self::BranchSecurity => "branch-security.topo.json",
            Self::EvpnDatacenter => "evpn-datacenter.topo.json",
            Self::ProviderMplsWan => "provider-mpls-wan.topo.json",
            Self::SpineLeafDatacenter => "spine-leaf-datacenter.topo.json",
            Self::CoreAccessComposites => "core-access-composites.topo.json",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SampleDefinition {
    pub id: SampleId,
    pub title: &'static str,
    pub summary: &'static str,
    pub nodes: usize,
    pub ports: usize,
    pub links: usize,
    pub tags: &'static [&'static str],
}

pub const SAMPLE_CATALOG: [SampleDefinition; 6] = [
    SampleDefinition {
        id: SampleId::CampusWorkbench,
        title: "分层园区工作台",
        summary: "从核心、汇聚到接入，观察跨层依赖与聚合故障范围。",
        nodes: 14,
        ports: 46,
        links: 23,
        tags: &["园区", "分层", "故障追踪"],
    },
    SampleDefinition {
        id: SampleId::BranchSecurity,
        title: "双出口安全分支",
        summary: "核对双出口、HRP 防火墙、双核心与无线终端的完整分层。",
        nodes: 11,
        ports: 39,
        links: 34,
        tags: &["分支", "HRP", "安全边界"],
    },
    SampleDefinition {
        id: SampleId::EvpnDatacenter,
        title: "EVPN 双活机房",
        summary: "查看双 Spine、Leaf 与边界 Leaf，以及 M-LAG 承载关系。",
        nodes: 8,
        ports: 34,
        links: 18,
        tags: &["数据中心", "EVPN/VXLAN", "M-LAG"],
    },
    SampleDefinition {
        id: SampleId::ProviderMplsWan,
        title: "运营商 MPLS 承载网",
        summary: "查看 P、PE、CE、双归属以及 Overlay 与控制平面。",
        nodes: 6,
        ports: 24,
        links: 12,
        tags: &["广域", "MPLS L3VPN", "双归属"],
    },
    SampleDefinition {
        id: SampleId::SpineLeafDatacenter,
        title: "Spine-Leaf 叶脊机房",
        summary: "观察 Spine-Leaf 并行链路与 Underlay 语义。",
        nodes: 6,
        ports: 22,
        links: 11,
        tags: &["数据中心", "Spine-Leaf", "Clos"],
    },
    SampleDefinition {
        id: SampleId::CoreAccessComposites,
        title: "核心网与接入网复合设备",
        summary: "检查核心网、接入网路由器与交换机的复合类型及 L3 上行关系。",
        nodes: 14,
        ports: 52,
        links: 26,
        tags: &["园区", "复合设备类型", "全量声明"],
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SampleResolveError {
    sample: SampleId,
    searched: Vec<PathBuf>,
}

impl SampleResolveError {
    pub fn sample(&self) -> SampleId {
        self.sample
    }

    pub fn searched(&self) -> &[PathBuf] {
        &self.searched
    }
}

impl fmt::Display for SampleResolveError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "未找到外部试用场景 {}。请确认 samples 目录随程序分发，或与当前工作目录同处",
            self.sample.file_name()
        )?;
        if !self.searched.is_empty() {
            let locations = self
                .searched
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join("；");
            write!(formatter, "。已检查：{locations}")?;
        }
        Ok(())
    }
}

impl std::error::Error for SampleResolveError {}

pub fn resolve_samples_dir() -> Result<PathBuf, SampleResolveError> {
    let candidates = samples_dir_candidates();
    if let Some(directory) = candidates.iter().find(|directory| {
        directory.join("README.md").is_file()
            && SAMPLE_CATALOG
                .iter()
                .all(|definition| directory.join(definition.id.file_name()).is_file())
    }) {
        return Ok(directory.clone());
    }

    Err(SampleResolveError {
        sample: SAMPLE_CATALOG[0].id,
        searched: candidates,
    })
}

pub fn resolve_sample(sample: SampleId) -> Result<PathBuf, SampleResolveError> {
    resolve_sample_in_directories(sample, &samples_dir_candidates())
}

pub fn resolve_sample_in_directories(
    sample: SampleId,
    candidates: &[PathBuf],
) -> Result<PathBuf, SampleResolveError> {
    candidates
        .iter()
        .map(|directory| directory.join(sample.file_name()))
        .find(|path| path.is_file())
        .ok_or_else(|| SampleResolveError {
            sample,
            searched: candidates.to_vec(),
        })
}

fn samples_dir_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(override_dir) = std::env::var_os(SAMPLES_ENV) {
        push_candidate(&mut candidates, PathBuf::from(override_dir));
    }

    if let Ok(executable) = std::env::current_exe() {
        if let Some(executable_dir) = executable.parent() {
            push_candidate(&mut candidates, executable_dir.join("samples"));
            if let Some(contents_dir) = executable_dir.parent() {
                push_candidate(
                    &mut candidates,
                    contents_dir.join("Resources").join("samples"),
                );
            }
        }
    }

    if let Ok(current_dir) = std::env::current_dir() {
        let mut ancestor = Some(current_dir);
        for _ in 0..6 {
            let Some(directory) = ancestor else {
                break;
            };
            push_candidate(&mut candidates, directory.join("samples"));
            ancestor = directory.parent().map(Path::to_path_buf);
        }
    }

    #[cfg(debug_assertions)]
    {
        push_candidate(
            &mut candidates,
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join("samples"),
        );
    }

    candidates
}

fn push_candidate(candidates: &mut Vec<PathBuf>, candidate: PathBuf) {
    if !candidates.iter().any(|existing| existing == &candidate) {
        candidates.push(candidate);
    }
}

pub fn definition(sample: SampleId) -> &'static SampleDefinition {
    SAMPLE_CATALOG
        .iter()
        .find(|definition| definition.id == sample)
        .expect("every SampleId has a catalog definition")
}

pub fn contains_valid_samples(directory: &Path) -> bool {
    fs::metadata(directory).is_ok_and(|metadata| metadata.is_dir())
        && directory.join("README.md").is_file()
        && SAMPLE_CATALOG
            .iter()
            .all(|definition| directory.join(definition.id.file_name()).is_file())
}

#[cfg(test)]
mod tests {
    use super::{
        resolve_sample, resolve_sample_in_directories, SampleId, SampleResolveError, SAMPLE_CATALOG,
    };
    use std::path::PathBuf;

    #[test]
    fn workspace_resolver_finds_every_curated_external_sample() {
        assert_eq!(SAMPLE_CATALOG.len(), 6);
        for definition in SAMPLE_CATALOG {
            let path = resolve_sample(definition.id)
                .unwrap_or_else(|error| panic!("{}: {error}", definition.id.file_name()));
            assert_eq!(
                path.file_name().and_then(|name| name.to_str()),
                Some(definition.id.file_name())
            );
            assert!(path.is_file());
        }
    }

    #[test]
    fn missing_sample_returns_graceful_error_with_searched_locations() {
        let candidates = vec![PathBuf::from("/definitely/missing/easytopo-samples")];
        let error =
            resolve_sample_in_directories(SampleId::CampusWorkbench, &candidates).unwrap_err();
        assert_eq!(error.sample(), SampleId::CampusWorkbench);
        assert_eq!(error.searched(), candidates.as_slice());
        let message = error.to_string();
        assert!(message.contains("campus-workbench.topo.json"));
        assert!(message.contains("/definitely/missing/easytopo-samples"));

        let error: SampleResolveError =
            resolve_sample_in_directories(SampleId::BranchSecurity, &candidates).unwrap_err();
        assert!(error.to_string().contains("branch-security.topo.json"));
    }
}
