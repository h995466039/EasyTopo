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
    MetroRing,
    SdWanHubSpoke,
    DualHubCampus,
    IpBearerMesh,
    AccessChain,
    WlanCampus,
    CollapsedCoreCampus,
    SecurityEdgeHa,
    CampusFabric,
    IpBearerDualHoming,
    MinimalCampus,
    MixedEnterprise,
    EnterpriseMesh,
    Campus3000,
    Campus10000,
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
            Self::MetroRing => "metro-ring.topo.json",
            Self::SdWanHubSpoke => "sd-wan-hub-spoke.topo.json",
            Self::DualHubCampus => "dual-hub-campus.topo.json",
            Self::IpBearerMesh => "ip-bearer-mesh.topo.json",
            Self::AccessChain => "access-chain.topo.json",
            Self::WlanCampus => "wlan-campus.topo.json",
            Self::CollapsedCoreCampus => "collapsed-core-campus.topo.json",
            Self::SecurityEdgeHa => "security-edge-ha.topo.json",
            Self::CampusFabric => "campus-fabric.topo.json",
            Self::IpBearerDualHoming => "ip-bearer-dual-homing.topo.json",
            Self::MinimalCampus => "minimal-campus.topo.json",
            Self::MixedEnterprise => "mixed-enterprise.topo.json",
            Self::EnterpriseMesh => "enterprise-mesh.topo.json",
            Self::Campus3000 => "campus-3000.topo.json",
            Self::Campus10000 => "campus-10000.topo.json",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SampleCategory {
    CampusBranch,
    DataCenter,
    WanProvider,
    WirelessSecurity,
    ScalePerformance,
}

impl SampleCategory {
    pub const ALL: [Self; 5] = [
        Self::CampusBranch,
        Self::DataCenter,
        Self::WanProvider,
        Self::WirelessSecurity,
        Self::ScalePerformance,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::CampusBranch => "园区与分支",
            Self::DataCenter => "数据中心",
            Self::WanProvider => "广域与承载",
            Self::WirelessSecurity => "无线与安全",
            Self::ScalePerformance => "规模与性能",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SampleScale {
    Minimal,
    Standard,
    Large,
    Stress,
}

impl SampleScale {
    pub const ALL: [Self; 4] = [Self::Minimal, Self::Standard, Self::Large, Self::Stress];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Minimal => "精简",
            Self::Standard => "标准",
            Self::Large => "大型",
            Self::Stress => "压力",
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
    pub category: SampleCategory,
    pub scale: SampleScale,
    pub solution: &'static str,
    pub solution_label: &'static str,
    pub topology: &'static str,
    pub topology_label: &'static str,
    pub featured: bool,
}

pub const SAMPLE_CATALOG: [SampleDefinition; 21] = [
    SampleDefinition {
        id: SampleId::CampusWorkbench,
        title: "分层园区工作台",
        summary: "从核心、汇聚到接入，观察跨层依赖与聚合故障范围。",
        nodes: 14,
        ports: 46,
        links: 23,
        tags: &["园区", "分层", "故障追踪"],
        category: SampleCategory::CampusBranch,
        scale: SampleScale::Standard,
        solution: "campus",
        solution_label: "园区网",
        topology: "hierarchical",
        topology_label: "分层拓扑",
        featured: true,
    },
    SampleDefinition {
        id: SampleId::BranchSecurity,
        title: "双出口安全分支",
        summary: "核对双出口、HRP 防火墙、双核心与无线终端的完整分层。",
        nodes: 11,
        ports: 37,
        links: 34,
        tags: &["分支", "HRP", "安全边界"],
        category: SampleCategory::WirelessSecurity,
        scale: SampleScale::Standard,
        solution: "branch",
        solution_label: "分支网",
        topology: "hierarchical",
        topology_label: "分层拓扑",
        featured: true,
    },
    SampleDefinition {
        id: SampleId::EvpnDatacenter,
        title: "EVPN 双活机房",
        summary: "查看双 Spine、Leaf 与边界 Leaf，以及 M-LAG 承载关系。",
        nodes: 8,
        ports: 34,
        links: 18,
        tags: &["数据中心", "EVPN/VXLAN", "M-LAG"],
        category: SampleCategory::DataCenter,
        scale: SampleScale::Standard,
        solution: "evpn_vxlan",
        solution_label: "EVPN/VXLAN",
        topology: "clos",
        topology_label: "Clos",
        featured: true,
    },
    SampleDefinition {
        id: SampleId::ProviderMplsWan,
        title: "运营商 MPLS 承载网",
        summary: "查看 P、PE、CE、双归属以及 Overlay 与控制平面。",
        nodes: 6,
        ports: 24,
        links: 12,
        tags: &["广域", "MPLS L3VPN", "双归属"],
        category: SampleCategory::WanProvider,
        scale: SampleScale::Standard,
        solution: "mpls_l3vpn",
        solution_label: "MPLS L3VPN",
        topology: "dual_homing",
        topology_label: "双归属",
        featured: true,
    },
    SampleDefinition {
        id: SampleId::SpineLeafDatacenter,
        title: "Spine-Leaf 叶脊机房",
        summary: "观察 Spine-Leaf 并行链路与 Underlay 语义。",
        nodes: 6,
        ports: 22,
        links: 11,
        tags: &["数据中心", "Spine-Leaf", "Clos"],
        category: SampleCategory::DataCenter,
        scale: SampleScale::Standard,
        solution: "data_center",
        solution_label: "数据中心",
        topology: "spine_leaf",
        topology_label: "Spine-Leaf",
        featured: true,
    },
    SampleDefinition {
        id: SampleId::CoreAccessComposites,
        title: "核心网与接入网复合设备",
        summary: "检查核心网、接入网路由器与交换机的复合类型及 L3 上行关系。",
        nodes: 14,
        ports: 52,
        links: 26,
        tags: &["园区", "复合设备类型", "全量声明"],
        category: SampleCategory::CampusBranch,
        scale: SampleScale::Standard,
        solution: "campus",
        solution_label: "园区网",
        topology: "hierarchical",
        topology_label: "分层拓扑",
        featured: true,
    },
    SampleDefinition {
        id: SampleId::MetroRing,
        title: "城域双环接入网",
        summary: "沿 P、PE、CE 双归属路径观察环网保护与 MPLS LSP。",
        nodes: 8,
        ports: 24,
        links: 13,
        tags: &["城域", "环网", "MPLS/LDP"],
        category: SampleCategory::WanProvider,
        scale: SampleScale::Standard,
        solution: "metro",
        solution_label: "城域网",
        topology: "ring",
        topology_label: "环网",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::SdWanHubSpoke,
        title: "SD-WAN 双中心分支",
        summary: "从双 Hub 与分支 AR 核对 IPsec Overlay、主备出口和分支角色。",
        nodes: 7,
        ports: 28,
        links: 14,
        tags: &["SD-WAN", "Hub-Spoke", "IPsec"],
        category: SampleCategory::WanProvider,
        scale: SampleScale::Standard,
        solution: "sd_wan",
        solution_label: "SD-WAN",
        topology: "hub_spoke",
        topology_label: "Hub-Spoke",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::DualHubCampus,
        title: "双中心园区互联",
        summary: "比较东西中心 Hub、汇聚 M-LAG 与接入双归属的冗余边界。",
        nodes: 10,
        ports: 30,
        links: 15,
        tags: &["园区", "双 Hub", "M-LAG"],
        category: SampleCategory::CampusBranch,
        scale: SampleScale::Standard,
        solution: "campus",
        solution_label: "园区网",
        topology: "dual_hub",
        topology_label: "双 Hub",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::IpBearerMesh,
        title: "IP 承载部分网状骨干",
        summary: "在 ASBR、P、PE、RR 之间追踪 BGP、MPLS、LDP 与 BFD 会话。",
        nodes: 8,
        ports: 32,
        links: 16,
        tags: &["IP 承载", "部分网状", "MPLS/LDP"],
        category: SampleCategory::WanProvider,
        scale: SampleScale::Standard,
        solution: "ip_bearer",
        solution_label: "IP 承载网",
        topology: "partial_mesh",
        topology_label: "部分网状",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::AccessChain,
        title: "沿线分级接入链",
        summary: "沿云出口、网关、汇聚、接入到终端核对链式依赖与主备保护。",
        nodes: 7,
        ports: 14,
        links: 7,
        tags: &["接入链", "链式", "保护"],
        category: SampleCategory::CampusBranch,
        scale: SampleScale::Standard,
        solution: "campus",
        solution_label: "园区网",
        topology: "chain",
        topology_label: "链式",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::WlanCampus,
        title: "无线园区 AC 与 AP",
        summary: "核对 WLAN 系统、AC、AP 及 CAPWAP 控制隧道与管理承载。",
        nodes: 9,
        ports: 22,
        links: 12,
        tags: &["无线局域网", "CAPWAP", "AC/AP"],
        category: SampleCategory::WirelessSecurity,
        scale: SampleScale::Standard,
        solution: "wlan",
        solution_label: "无线局域网",
        topology: "hierarchical",
        topology_label: "分层拓扑",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::CollapsedCoreCampus,
        title: "核心汇聚简化园区",
        summary: "观察简化核心同时承担汇聚职责时的 VRRP、M-LAG 与接入上行。",
        nodes: 8,
        ports: 26,
        links: 13,
        tags: &["园区", "核心汇聚简化", "VRRP"],
        category: SampleCategory::CampusBranch,
        scale: SampleScale::Standard,
        solution: "campus",
        solution_label: "园区网",
        topology: "collapsed_core",
        topology_label: "核心汇聚简化",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::SecurityEdgeHa,
        title: "双归属安全边界",
        summary: "从云出口到 HRP 防火墙、出口路由、站点 AR 与服务器核对双归属。",
        nodes: 8,
        ports: 30,
        links: 15,
        tags: &["安全边界", "HRP", "IPsec"],
        category: SampleCategory::WirelessSecurity,
        scale: SampleScale::Standard,
        solution: "security_edge",
        solution_label: "安全边界",
        topology: "dual_homing",
        topology_label: "双归属",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::CampusFabric,
        title: "园区 VXLAN Fabric",
        summary: "查看 Spine、业务 Leaf、边界 Leaf 与服务器之间的 EVPN/VXLAN 承载。",
        nodes: 8,
        ports: 30,
        links: 15,
        tags: &["园区 Fabric", "VXLAN", "EVPN"],
        category: SampleCategory::CampusBranch,
        scale: SampleScale::Standard,
        solution: "campus_fabric",
        solution_label: "园区 Fabric",
        topology: "spine_leaf",
        topology_label: "Spine-Leaf",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::IpBearerDualHoming,
        title: "IP 承载双归属骨干",
        summary: "沿 ASBR、P、PE、CE 核对 IS-IS、LDP、RSVP-TE 与 BFD 的双归属路径。",
        nodes: 8,
        ports: 35,
        links: 18,
        tags: &["IP 承载", "双归属", "RSVP-TE"],
        category: SampleCategory::WanProvider,
        scale: SampleScale::Standard,
        solution: "ip_bearer",
        solution_label: "IP 承载网",
        topology: "dual_homing",
        topology_label: "双归属",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::MinimalCampus,
        title: "轻量园区最小信息包",
        summary: "以核心、接入与服务器三台网元快速体验层级和影响追踪。",
        nodes: 3,
        ports: 4,
        links: 2,
        tags: &["园区", "精简", "快速走查"],
        category: SampleCategory::CampusBranch,
        scale: SampleScale::Minimal,
        solution: "campus",
        solution_label: "园区网",
        topology: "hierarchical",
        topology_label: "分层拓扑",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::MixedEnterprise,
        title: "园区与机房混合互联",
        summary: "在园区层级、广域 Hub 与机房边界 Leaf 之间核对混合拓扑和跨域承载。",
        nodes: 10,
        ports: 34,
        links: 17,
        tags: &["混合拓扑", "园区", "数据中心"],
        category: SampleCategory::CampusBranch,
        scale: SampleScale::Standard,
        solution: "campus",
        solution_label: "园区网",
        topology: "mixed",
        topology_label: "混合拓扑",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::EnterpriseMesh,
        title: "广域全网状骨干",
        summary: "沿四台 P 的全网状邻接与 PE/CE 双归属查看 IS-IS 和 MPLS VPN。",
        nodes: 8,
        ports: 30,
        links: 15,
        tags: &["广域", "全网状", "MPLS VPN"],
        category: SampleCategory::WanProvider,
        scale: SampleScale::Standard,
        solution: "wan",
        solution_label: "广域网",
        topology: "mesh",
        topology_label: "全网状",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::Campus3000,
        title: "大型园区 3,000 网元",
        summary: "以 3,000 网元、18,000 端口和 9,000 链路验证大型园区浏览性能。",
        nodes: 3000,
        ports: 18000,
        links: 9000,
        tags: &["大型", "性能", "3,000 网元"],
        category: SampleCategory::ScalePerformance,
        scale: SampleScale::Large,
        solution: "campus",
        solution_label: "园区网",
        topology: "hierarchical",
        topology_label: "分层拓扑",
        featured: false,
    },
    SampleDefinition {
        id: SampleId::Campus10000,
        title: "压力园区 10,000 网元",
        summary: "以 10,000 网元、60,000 端口和 30,000 链路验证压力场景性能。",
        nodes: 10000,
        ports: 60000,
        links: 30000,
        tags: &["压力", "性能", "10,000 网元"],
        category: SampleCategory::ScalePerformance,
        scale: SampleScale::Stress,
        solution: "campus",
        solution_label: "园区网",
        topology: "hierarchical",
        topology_label: "分层拓扑",
        featured: false,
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
        definition, resolve_sample, resolve_sample_in_directories, SampleCategory, SampleId,
        SampleResolveError, SampleScale, SAMPLE_CATALOG,
    };
    use std::collections::HashSet;
    use std::path::PathBuf;

    #[test]
    fn workspace_resolver_finds_every_curated_external_sample() {
        assert_eq!(SAMPLE_CATALOG.len(), 21);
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
    fn catalog_metadata_covers_categories_scales_and_featured_entries() {
        let mut file_names = HashSet::new();
        let mut categories = HashSet::new();
        let mut scales = HashSet::new();

        for definition in SAMPLE_CATALOG {
            assert!(file_names.insert(definition.id.file_name()));
            assert!(definition.nodes > 0);
            assert!(definition.ports > 0);
            assert!(definition.links > 0);
            assert!(!definition.solution.is_empty());
            assert!(!definition.solution_label.is_empty());
            assert!(!definition.topology.is_empty());
            assert!(!definition.topology_label.is_empty());
            assert!(!definition.tags.is_empty());
            categories.insert(definition.category);
            scales.insert(definition.scale);
        }

        for category in SampleCategory::ALL {
            assert!(categories.contains(&category));
            assert!(!category.label().is_empty());
        }
        for scale in SampleScale::ALL {
            assert!(scales.contains(&scale));
            assert!(!scale.label().is_empty());
        }

        let featured = SAMPLE_CATALOG
            .iter()
            .filter(|definition| definition.featured)
            .map(|definition| definition.id)
            .collect::<HashSet<_>>();
        assert_eq!(featured.len(), 6);
        for id in [
            SampleId::CampusWorkbench,
            SampleId::BranchSecurity,
            SampleId::EvpnDatacenter,
            SampleId::ProviderMplsWan,
            SampleId::SpineLeafDatacenter,
            SampleId::CoreAccessComposites,
        ] {
            assert!(featured.contains(&id));
        }

        let minimal = definition(SampleId::MinimalCampus);
        assert_eq!((minimal.nodes, minimal.ports, minimal.links), (3, 4, 2));
        assert_eq!(minimal.scale, SampleScale::Minimal);

        let large = definition(SampleId::Campus3000);
        assert_eq!((large.nodes, large.ports, large.links), (3000, 18000, 9000));
        assert_eq!(large.scale, SampleScale::Large);

        let stress = definition(SampleId::Campus10000);
        assert_eq!(
            (stress.nodes, stress.ports, stress.links),
            (10000, 60000, 30000)
        );
        assert_eq!(stress.scale, SampleScale::Stress);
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
