use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{json, Value};
use topo_core::datacom::{
    canonical_control_role, canonical_device_type, canonical_domain, canonical_link_kind,
    canonical_plane, canonical_protection, canonical_protocol, canonical_redundancy_mode,
    canonical_redundancy_state, canonical_role, canonical_solution, canonical_topology,
    compare_roles, control_role_label, device_category, device_type_label, domain_label,
    link_kind_label, plane_label, protection_label, protocol_label, redundancy_mode_label,
    redundancy_state_label, role_label, role_rank, solution_label, sort_roles, topology_label,
    DatacomIssueKind, DeviceCategory, LevelSource, LinkFacts, DATACOM_ISSUE_LIMIT,
};
use topo_core::{validate_bytes, Limits, Tier};

fn never_cancel() -> impl Fn() -> bool + Sync {
    || false
}

fn validate_json(value: &Value) -> topo_core::ValidatedPackage {
    let bytes = serde_json::to_vec(value).expect("test JSON serializes");
    let cancel = never_cancel();
    validate_bytes(&bytes, &Limits::default(), &cancel).expect("package is valid")
}

#[test]
fn canonical_vocabulary_and_labels_cover_required_aliases() {
    let solutions = [
        ("Campus", "campus"),
        ("园区 Fabric", "campus_fabric"),
        ("数据中心", "data_center"),
        ("EVPN", "evpn"),
        ("VXLAN", "vxlan"),
        ("EVPN/VXLAN", "evpn_vxlan"),
        ("SD-WAN", "sd_wan"),
        ("MPLS-L3VPN", "mpls_l3vpn"),
        ("IP Bearer", "ip_bearer"),
        ("WAN", "wan"),
        ("branch network", "branch"),
        ("安全边界", "security_edge"),
        ("无线局域网", "wlan"),
        ("Metro", "metro"),
    ];
    for (input, expected) in solutions {
        assert_eq!(canonical_solution(input), Some(expected), "{input}");
    }

    let topologies = [
        ("Hierarchical", "hierarchical"),
        ("collapsed-core", "collapsed_core"),
        ("Spine Leaf", "spine_leaf"),
        ("Clos", "clos"),
        ("Hub-Spoke", "hub_spoke"),
        ("双 Hub", "dual_hub"),
        ("双归属", "dual_homing"),
        ("Ring", "ring"),
        ("Chain", "chain"),
        ("Mesh", "mesh"),
        ("partial-mesh", "partial_mesh"),
        ("P2P", "point_to_point"),
        ("Mixed", "mixed"),
    ];
    for (input, expected) in topologies {
        assert_eq!(canonical_topology(input), Some(expected), "{input}");
    }

    let device_types = [
        ("Router", "router"),
        ("AR 路由器", "ar"),
        ("S 交换机", "s_switch"),
        ("交换机", "switch"),
        ("CE 数据中心交换机", "ce_switch"),
        ("FW 防火墙", "firewall"),
        ("核心网 路由器", "router"),
        ("核心网 ROUTER", "router"),
        ("接入网 交换机", "switch"),
        ("接入网 SWITCH", "switch"),
        ("接入网 路由器", "router"),
        ("WLAN", "wlan"),
        ("华为 AR 路由器", "ar"),
        ("华为AR路由器", "ar"),
        ("HUAWEI AR 路由器", "ar"),
        ("Huawei AR Router", "ar"),
        ("华为 AR", "ar"),
        ("华为AR", "ar"),
        ("Huawei AR", "ar"),
        ("HuaweiAR", "ar"),
        ("华为 S 交换机", "s_switch"),
        ("华为S交换机", "s_switch"),
        ("Huawei S Switch", "s_switch"),
        ("华为 S", "s_switch"),
        ("华为S", "s_switch"),
        ("Huawei S", "s_switch"),
        ("HuaweiS", "s_switch"),
        ("华为 CE 数据中心交换机", "ce_switch"),
        ("HUAWEI CE 数据中心交换机", "ce_switch"),
        ("Huawei CE Data Center Switch", "ce_switch"),
        ("华为 CE", "ce_switch"),
        ("华为CE", "ce_switch"),
        ("Huawei CE", "ce_switch"),
        ("HuaweiCE", "ce_switch"),
        ("华为 CE 交换机", "ce_switch"),
        ("华为CE交换机", "ce_switch"),
        ("华为 CE Switch", "ce_switch"),
        ("华为CE Switch", "ce_switch"),
        ("Huawei CE Switch", "ce_switch"),
        ("Huawei CE 交换机", "ce_switch"),
        ("Huawei CESwitch", "ce_switch"),
        ("CloudEngine", "ce_switch"),
        ("cloud engine", "ce_switch"),
        ("华为 CloudEngine", "ce_switch"),
        ("华为 FW 防火墙", "firewall"),
        ("HUAWEI FW 防火墙", "firewall"),
        ("Huawei FW Firewall", "firewall"),
        ("华为 FW", "firewall"),
        ("华为FW", "firewall"),
        ("Huawei FW", "firewall"),
        ("HuaweiFW", "firewall"),
        ("wlan", "wlan"),
        ("W LAN", "wlan"),
        ("Wireless LAN", "wlan"),
        ("华为 WLAN", "wlan"),
        ("华为WLAN", "wlan"),
        ("Huawei WLAN", "wlan"),
        ("HuaweiWLAN", "wlan"),
        ("Huawei Wireless LAN", "wlan"),
        ("HUAWEI WIRELESS  LAN", "wlan"),
        ("华为无线局域网", "wlan"),
        ("华为 无线 局域网", "wlan"),
        ("华为 WLAN 系统", "wlan"),
        ("华为WLAN系统", "wlan"),
        ("华为无线系统", "wlan"),
        ("华为 无线 系统", "wlan"),
        ("AC", "ac"),
        ("WLC", "ac"),
        ("wireless_controller_device", "ac"),
        ("AP", "ap"),
        ("wireless_access_point", "ap"),
        ("Server", "server"),
        ("Cloud", "cloud"),
        ("其他", "other"),
    ];
    for (input, expected) in device_types {
        assert_eq!(canonical_device_type(input), Some(expected), "{input}");
    }
    for unsupported in [
        "华为 AR 路由器管理节点",
        "CloudEngine 6800",
        "S 交换机专用说明",
        "华为 FW 防火墙策略",
        "华为 AR 系列",
        "Huawei CE6800",
        "华为 S 系列",
        "华为 FW 管理",
        "华为 WLAN 控制器",
        "Huawei Wireless LAN Controller",
        "华为无线局域网接入点",
        "自定义无线系统",
    ] {
        assert_eq!(canonical_device_type(unsupported), None, "{unsupported}");
    }
    assert_eq!(canonical_device_type("CE"), Some("ce_switch"));
    assert_eq!(canonical_role("CE"), Some("ce"));
    for alias in [
        "华为 AR",
        "华为CE",
        "华为S",
        "华为FW",
        "华为WLAN",
        "Huawei AR",
        "Huawei CE",
        "Huawei S",
        "Huawei FW",
        "Huawei WLAN",
        "Huawei Wireless LAN",
        "华为无线局域网",
        "华为 WLAN 系统",
        "华为无线系统",
    ] {
        assert_eq!(canonical_role(alias), None, "{alias}");
        assert_eq!(canonical_domain(alias), None, "{alias}");
        assert_eq!(canonical_solution(alias), None, "{alias}");
        assert_eq!(canonical_link_kind(alias), None, "{alias}");
    }
    assert_eq!(device_type_label("Huawei Wireless LAN"), "无线系统 (WLAN)");
    assert_eq!(role_label("Huawei Wireless LAN"), "Huawei Wireless LAN");
    assert_eq!(device_type_label("华为无线局域网"), "无线系统 (WLAN)");
    assert_eq!(role_label("华为无线局域网"), "华为无线局域网");
    assert_eq!(device_type_label("自定义无线系统"), "自定义无线系统");
    assert_eq!(role_label("自定义无线系统"), "自定义无线系统");

    for (input, expected) in [
        ("Core-Network", "core_network"),
        ("access network", "access_network"),
        ("Backbone", "backbone"),
        ("园区网", "campus"),
        ("Data-Center", "data_center"),
        ("WAN", "wan"),
        ("Wireless", "wireless"),
    ] {
        assert_eq!(canonical_domain(input), Some(expected), "{input}");
    }

    let roles = [
        ("Super-Spine", "super_spine"),
        ("SPINE", "spine"),
        ("leaf", "leaf"),
        ("边界 Leaf", "border_leaf"),
        ("业务 Leaf", "service_leaf"),
        ("VTEP", "vtep"),
        ("核心", "core"),
        ("核心交换机", "core"),
        ("Aggregation", "aggregation"),
        ("汇聚交换机", "aggregation"),
        ("Distribution", "distribution"),
        ("core_router", "core"),
        ("aggregation_router", "aggregation"),
        ("access_router", "access"),
        ("接入层", "access"),
        ("接入交换机", "access"),
        ("collapsed core", "collapsed_core"),
        ("Edge", "edge"),
        ("Gateway", "gateway"),
        ("gateway_router", "gateway"),
        ("出口路由器", "gateway"),
        ("防火墙", "firewall"),
        ("Hub", "hub"),
        ("Spoke", "spoke"),
        ("Branch", "branch"),
        ("CPE", "cpe"),
        ("P", "p"),
        ("PE", "pe"),
        ("CE", "ce"),
        ("RR", "rr"),
        ("ASBR", "asbr"),
        ("AC", "ac"),
        ("WLC", "ac"),
        ("wireless_lan_controller", "ac"),
        ("AP", "ap"),
        ("Server", "server"),
    ];
    for (input, expected) in roles {
        assert_eq!(canonical_role(input), Some(expected), "{input}");
    }

    for (input, expected) in [
        ("peer-link", "peer_link"),
        ("Keepalive", "keepalive"),
        ("heart-beat", "heartbeat"),
        ("Stack", "stack"),
        ("member", "member"),
        ("LAG", "lag"),
        ("Trunk", "trunk"),
        ("Access", "access"),
        ("uplink", "uplink"),
        ("downlink", "downlink"),
        ("interconnect", "interconnect"),
        ("routed", "routed"),
        ("OSPF", "ospf"),
        ("IS-IS", "isis"),
        ("BGP", "bgp"),
        ("EVPN", "evpn"),
        ("VXLAN", "vxlan"),
        ("VPN", "vpn"),
        ("CAPWAP Tunnel", "capwap"),
        ("GRE Tunnel", "gre"),
        ("MPLS-LSP", "mpls_lsp"),
        ("IPsec", "ipsec"),
        ("tunnel", "tunnel"),
        ("wireless", "wireless"),
        ("主", "primary"),
        ("备", "backup"),
        ("备份", "backup"),
        ("ECMP", "ecmp"),
    ] {
        assert_eq!(canonical_link_kind(input), Some(expected), "{input}");
    }

    for (input, expected) in [
        ("Underlay", "underlay"),
        ("overlay", "overlay"),
        ("forwarding", "data"),
        ("business", "data"),
        ("业务面", "data"),
        ("转发面", "data"),
        ("控制面", "control"),
        ("Management", "management"),
    ] {
        assert_eq!(canonical_plane(input), Some(expected), "{input}");
    }
    for (input, expected) in [
        ("primary", "primary"),
        ("BACKUP", "backup"),
        ("等价路由", "ecmp"),
        ("主", "primary"),
        ("备", "backup"),
        ("双机热备", "active_standby"),
    ] {
        assert_eq!(canonical_protection(input), Some(expected), "{input}");
    }
    for (input, expected) in [
        ("OSPFv2", "ospf"),
        ("IS-IS", "isis"),
        ("BGP4", "bgp"),
        ("EVPN", "evpn"),
        ("VXLAN", "vxlan"),
        ("VRRPv3", "vrrp"),
        ("HSRPv2", "hsrp"),
        ("MLAG", "mlag"),
        ("M-LAG", "mlag"),
        ("HRP", "hrp"),
        ("LACP", "lacp"),
        ("802.3ad", "lacp"),
        ("MPLS", "mpls"),
        ("LDP", "ldp"),
        ("RSVP-TE", "rsvp_te"),
        ("BFD", "bfd"),
        ("IPsec", "ipsec"),
        ("CAPWAP", "capwap"),
        ("CAPWAP Control", "capwap"),
        ("capwap_data", "capwap"),
        ("STP", "stp"),
        ("802.1D", "stp"),
        ("IEEE 802.1D", "stp"),
        ("RSTP", "rstp"),
        ("802.1w", "rstp"),
        ("IEEE 802.1w", "rstp"),
        ("MSTP", "mstp"),
        ("802.1s", "mstp"),
        ("IEEE 802.1s", "mstp"),
        ("VLAN", "vlan"),
        ("802.1Q", "vlan"),
        ("IEEE 802.1Q", "vlan"),
        ("DHCPv4", "dhcp"),
        ("DHCPv6", "dhcp"),
        ("ARP", "arp"),
        ("GRE", "gre"),
    ] {
        assert_eq!(canonical_protocol(input), Some(expected), "{input}");
    }
    assert_eq!(canonical_protocol("H3C HRP"), None);
    for (input, expected) in [
        ("Active-Standby", "active_standby"),
        ("双活", "active_active"),
        ("双机热备", "active_standby"),
        ("双机主备", "active_standby"),
        ("集群", "cluster"),
        ("Stack", "stack"),
        ("Unknown", "unknown"),
    ] {
        assert_eq!(canonical_redundancy_mode(input), Some(expected), "{input}");
    }
    for (input, expected) in [
        ("Master", "active"),
        ("主机", "active"),
        ("主", "active"),
        ("备", "standby"),
        ("备用", "standby"),
        ("Member", "member"),
        ("未知", "unknown"),
    ] {
        assert_eq!(canonical_redundancy_state(input), Some(expected), "{input}");
    }
    for (input, expected) in [
        ("主", "primary"),
        ("主机", "primary"),
        ("Backup", "secondary"),
        ("备机", "secondary"),
    ] {
        assert_eq!(canonical_control_role(input), Some(expected), "{input}");
    }

    assert_eq!(device_category("CE"), DeviceCategory::Switching);
    assert_eq!(device_category("Switch"), DeviceCategory::Switching);
    assert_eq!(device_category("AR"), DeviceCategory::Routing);
    assert_eq!(device_category("防火墙"), DeviceCategory::Security);
    assert_eq!(device_category("AP"), DeviceCategory::Wireless);
    assert_eq!(device_category("Server"), DeviceCategory::Compute);
    assert_eq!(device_category("Cloud"), DeviceCategory::Cloud);
    assert_eq!(device_category("未知词"), DeviceCategory::Unknown);

    assert_eq!(solution_label("sd-wan"), "SD-WAN");
    assert_eq!(solution_label("EVPN"), "EVPN");
    assert_eq!(solution_label("VXLAN"), "VXLAN");
    assert_eq!(topology_label("hub_spoke"), "Hub-Spoke");
    assert_eq!(device_type_label("s"), "交换机 (S)");
    assert_eq!(device_type_label("switch"), "交换机");
    assert_eq!(device_type_label("CE"), "CE 数据中心交换机");
    assert_eq!(device_type_label("FW"), "FW 防火墙");
    assert_eq!(device_type_label("核心网 路由器"), "路由器");
    assert_eq!(device_type_label("WLC"), "无线控制器 (AC)");
    assert_eq!(
        device_type_label("wireless_access_point"),
        "无线接入点 (AP)"
    );
    assert_eq!(domain_label("data_center"), "数据中心");
    assert_eq!(role_label("border_leaf"), "边界 Leaf");
    assert_eq!(role_label("core_router"), "核心");
    assert_eq!(role_label("wireless_lan_controller"), "AC");
    assert_eq!(link_kind_label("heartbeat"), "心跳");
    assert_eq!(link_kind_label("CAPWAP Tunnel"), "CAPWAP");
    assert_eq!(link_kind_label("GRE Tunnel"), "GRE");
    assert_eq!(plane_label("control"), "控制面");
    assert_eq!(plane_label("转发面"), "数据面");
    assert_eq!(protection_label("backup"), "备用");
    assert_eq!(protocol_label("VRRPv3"), "VRRP");
    assert_eq!(protocol_label("HRP"), "HRP");
    assert_eq!(protocol_label("CAPWAP Control"), "CAPWAP");
    assert_eq!(protocol_label("802.1Q"), "VLAN");
    assert_eq!(protocol_label("IEEE 802.1D"), "STP");
    assert_eq!(protocol_label("DHCPv6"), "DHCP");
    assert_eq!(protocol_label("H3C HRP"), "H3C HRP");
    assert_eq!(redundancy_mode_label("active_active"), "双活");
    assert_eq!(redundancy_state_label("standby"), "备用");
    assert_eq!(control_role_label("secondary"), "备控");
    assert_eq!(role_label("未收录角色"), "未收录角色");

    assert!(role_rank("super_spine") < role_rank("spine"));
    assert!(role_rank("spine") < role_rank("leaf"));
    assert_eq!(role_rank("leaf"), role_rank("border_leaf"));
    assert_eq!(role_rank("leaf"), role_rank("service_leaf"));
    assert_eq!(role_rank("vtep"), role_rank("leaf"));
    assert!(role_rank("leaf") < role_rank("server"));
    assert_eq!(compare_roles("leaf", "spine"), std::cmp::Ordering::Greater);
    let mut roles = vec![
        "custom-role".to_owned(),
        "leaf".to_owned(),
        "spine".to_owned(),
    ];
    sort_roles(&mut roles);
    assert_eq!(roles, vec!["spine", "leaf", "custom-role"]);

    let peer_link = LinkFacts {
        kind: Some("peer_link".to_owned()),
        ..LinkFacts::default()
    };
    assert!(!peer_link.is_control_only());
    let control_over_peer = LinkFacts {
        kind: Some("peer_link".to_owned()),
        plane: Some("control".to_owned()),
        ..LinkFacts::default()
    };
    assert!(control_over_peer.is_control_only());
}

#[test]
fn protocol_aliases_are_exact_and_unknown_values_keep_trimmed_text() {
    for (input, expected_label) in [
        ("OSPF", "OSPF"),
        ("IS-IS", "IS-IS"),
        ("BGP", "BGP"),
        ("EVPN", "EVPN"),
        ("VXLAN", "VXLAN"),
        ("VRRP", "VRRP"),
        ("MLAG", "MLAG"),
        ("HRP", "HRP"),
        ("LACP", "LACP"),
        ("MPLS", "MPLS"),
        ("LDP", "LDP"),
        ("RSVP-TE", "RSVP-TE"),
        ("BFD", "BFD"),
        ("IPsec", "IPsec"),
        ("CAPWAP", "CAPWAP"),
        ("STP", "STP"),
        ("RSTP", "RSTP"),
        ("MSTP", "MSTP"),
        ("VLAN", "VLAN"),
        ("DHCP", "DHCP"),
        ("ARP", "ARP"),
        ("GRE", "GRE"),
        ("HSRP", "HSRP"),
    ] {
        assert_eq!(protocol_label(input), expected_label, "{input}");
    }

    for unknown in [
        "H3C HRP",
        "H3C HSRP",
        "vendor CAPWAP",
        "802.1Q-aware",
        "MPLS L3VPN",
        "BGP EVPN",
    ] {
        assert_eq!(canonical_protocol(unknown), None, "{unknown}");
    }

    assert_eq!(canonical_protocol("  capwap_control  "), Some("capwap"));
    assert_eq!(protocol_label("  vendor protocol  "), "vendor protocol");
    assert_eq!(link_kind_label("  custom tunnel  "), "custom tunnel");
    assert_eq!(plane_label("  custom plane  "), "custom plane");
}

#[test]
fn datacenter_ordering_holds_for_solution_and_topology_declarations() {
    for (extension, expected_source) in [
        (json!({"solution": "evpn_vxlan"}), LevelSource::SolutionRole),
        (
            json!({"solution": "data_center"}),
            LevelSource::SolutionRole,
        ),
        (json!({"topology": "spine_leaf"}), LevelSource::TopologyRole),
        (json!({"topology": "clos"}), LevelSource::TopologyRole),
    ] {
        let roles = [
            ("super", "Super-Spine"),
            ("spine", "Spine"),
            ("leaf", "Leaf"),
            ("border", "Border-Leaf"),
            ("service", "Service Leaf"),
            ("vtep", "VTEP"),
            ("server", "Server"),
        ];
        let nodes: Vec<Value> = roles
            .iter()
            .map(|(id, role)| {
                json!({
                    "id": id,
                    "name": role,
                    "tier": "access",
                    "layers": ["physical"],
                    "extensions": {"cn.easytopo.datacom": {"role": role}}
                })
            })
            .collect();
        let value = json!({
            "schema_version": "1.0",
            "network_id": "datacenter-order",
            "name": "Datacenter order",
            "extensions": {"cn.easytopo.datacom": extension},
            "nodes": nodes,
            "ports": [],
            "links": []
        });

        let package = validate_json(&value);
        let datacom = &package.datacom;
        let placements: Vec<_> = (0..7)
            .map(|index| datacom.resolve_level(index, Tier::Access).unwrap())
            .collect();
        assert!(placements.iter().all(|item| item.source == expected_source));
        assert!(placements[0].order < placements[1].order);
        assert!(placements[1].order < placements[2].order);
        assert_eq!(placements[2].order, placements[3].order);
        assert_eq!(placements[2].order, placements[4].order);
        assert_eq!(placements[2].order, placements[5].order);
        assert!(placements[2].order < placements[6].order);
    }
}

#[test]
fn topology_roles_are_comparable_with_tier_fallback_and_wlan() {
    let role_nodes = [
        ("core", "core"),
        ("agg", "aggregation"),
        ("access", "access"),
        ("super", "super_spine"),
        ("spine", "spine"),
        ("leaf", "leaf"),
        ("p", "P"),
        ("pe", "PE"),
        ("ce", "CE"),
        ("hub", "hub"),
        ("spoke", "spoke"),
        ("ac", "AC"),
        ("ap", "AP"),
    ];
    let mut nodes: Vec<Value> = role_nodes
        .iter()
        .map(|(id, role)| {
            json!({
                "id": id,
                "name": id,
                "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"role": role}}
            })
        })
        .collect();
    nodes.push(json!({
        "id": "unannotated-access",
        "name": "Unannotated access",
        "tier": "access",
        "layers": ["physical"]
    }));
    let value = json!({
        "schema_version": "1.0",
        "network_id": "role-order",
        "name": "Role order",
        "extensions": {"cn.easytopo.datacom": {"topology": "hierarchical"}},
        "nodes": nodes,
        "ports": [],
        "links": []
    });
    let package = validate_json(&value);
    let datacom = &package.datacom;
    let placement = |index: u32| datacom.resolve_level(index, Tier::Unknown).unwrap();

    assert_eq!(placement(0).order, 0);
    assert_eq!(placement(1).order, 1);
    assert_eq!(placement(2).order, 2);
    assert_eq!(placement(2).source, LevelSource::TopologyRole);
    assert!(placement(3).order < placement(4).order);
    assert!(placement(4).order < placement(5).order);
    assert!(placement(6).order < placement(7).order);
    assert!(placement(7).order < placement(8).order);
    assert!(placement(9).order < placement(10).order);
    assert!(placement(11).order < placement(12).order);

    let unannotated = datacom.resolve_level(13, Tier::Access).unwrap();
    assert_eq!(unannotated.source, LevelSource::BaseTier);
    assert_eq!(placement(2).order, unannotated.order);
}

#[test]
fn custom_level_role_index_uses_lowest_order_and_supports_branch_layout() {
    let value = json!({
        "schema_version": "1.0",
        "network_id": "branch-levels",
        "name": "Branch levels",
        "extensions": {"cn.easytopo.datacom": {
            "topology": "dual_homing",
            "levels": [
                {"id": "gateway", "name": "双出口网关", "order": 0, "roles": ["gateway", "edge"]},
                {"id": "firewall", "name": "防火墙", "order": 1, "roles": ["firewall"]},
                {"id": "legacy-switch", "name": "旧交换层", "order": 7, "roles": ["core", "access"]},
                {"id": "optimized-switch", "name": "优化交换层", "order": 2, "roles": ["access"]},
                {"id": "optimized-core", "name": "核心交换层", "order": 2, "roles": ["core"]},
                {"id": "ap", "name": "无线接入", "order": 3, "roles": ["ap"]}
            ]
        }},
        "nodes": [
            {"id": "gw", "name": "GW", "layers": ["physical"], "extensions": {"cn.easytopo.datacom": {"role": "gateway"}}},
            {"id": "fw", "name": "FW", "layers": ["physical"], "extensions": {"cn.easytopo.datacom": {"role": "firewall"}}},
            {"id": "sw-core", "name": "Core", "layers": ["physical"], "extensions": {"cn.easytopo.datacom": {"role": "core"}}},
            {"id": "sw-access", "name": "Access", "layers": ["physical"], "extensions": {"cn.easytopo.datacom": {"role": "access"}}},
            {"id": "ap", "name": "AP", "layers": ["physical"], "extensions": {"cn.easytopo.datacom": {"role": "ap"}}},
            {"id": "explicit", "name": "Explicit", "layers": ["physical"], "extensions": {"cn.easytopo.datacom": {"level": "legacy-switch"}}}
        ],
        "ports": [],
        "links": []
    });
    let package = validate_json(&value);
    let datacom = &package.datacom;
    assert_eq!(
        datacom
            .levels
            .iter()
            .map(|level| level.order)
            .collect::<Vec<_>>(),
        vec![0, 1, 2, 2, 3, 7]
    );
    let orders: Vec<u64> = (0..5)
        .map(|index| {
            let placement = datacom.resolve_level(index, Tier::Unknown).unwrap();
            assert_eq!(placement.source, LevelSource::CustomRoles);
            placement.order
        })
        .collect();
    assert_eq!(orders[0], 0);
    assert_eq!(orders[1], 1);
    assert_eq!(orders[2], 2);
    assert_eq!(orders[3], 2);
    assert_eq!(orders[4], 3);
    assert!(orders[0] < orders[1]);
    assert!(orders[1] < orders[3]);
    assert_eq!(orders[2], orders[3]);
    assert!(orders[3] < orders[4]);
    let explicit = datacom.resolve_level(5, Tier::Unknown).unwrap();
    assert_eq!(explicit.source, LevelSource::Explicit);
    assert_eq!(explicit.level_id, Some("legacy-switch"));
    assert_eq!(explicit.order, 7);
}

#[test]
fn level_resolution_falls_back_from_unmapped_solution_to_topology_then_tier() {
    let value = json!({
        "schema_version": "1.0",
        "network_id": "resolution-fallback",
        "name": "Resolution fallback",
        "extensions": {"cn.easytopo.datacom": {
            "solution": "sd_wan",
            "topology": "spine_leaf"
        }},
        "nodes": [
            {"id": "hub", "name": "Hub", "tier": "access", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "hub"}}},
            {"id": "spine", "name": "Spine", "tier": "access", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "spine"}}},
            {"id": "gateway", "name": "Gateway", "tier": "access", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "gateway"}}}
        ],
        "ports": [],
        "links": []
    });
    let package = validate_json(&value);
    let datacom = &package.datacom;

    let hub = datacom
        .resolve_level(package.index.node_index("hub").unwrap(), Tier::Access)
        .unwrap();
    assert_eq!(hub.source, LevelSource::SolutionRole);
    assert_eq!(hub.order, 0);

    let spine = datacom
        .resolve_level(package.index.node_index("spine").unwrap(), Tier::Access)
        .unwrap();
    assert_eq!(spine.source, LevelSource::TopologyRole);
    assert_eq!(spine.order, 1);

    let gateway = datacom
        .resolve_level(package.index.node_index("gateway").unwrap(), Tier::Access)
        .unwrap();
    assert_eq!(gateway.source, LevelSource::BaseTier);
    assert_eq!(gateway.order, 2);
}

#[test]
fn branch_and_security_edge_solution_roles_keep_exit_and_firewall_above_access() {
    for solution in ["branch", "security_edge"] {
        let value = json!({
            "schema_version": "1.0",
            "network_id": format!("{solution}-semantic-order"),
            "name": "Site semantic order",
            "extensions": {"cn.easytopo.datacom": {
                "solution": solution,
                "topology": "hierarchical"
            }},
            "nodes": [
                {"id": "edge", "name": "Edge", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "edge"}}},
                {"id": "gateway", "name": "Gateway", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "gateway"}}},
                {"id": "hub", "name": "Hub", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "hub"}}},
                {"id": "cpe", "name": "CPE", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "cpe"}}},
                {"id": "branch", "name": "Branch", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "branch"}}},
                {"id": "spoke", "name": "Spoke", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "spoke"}}},
                {"id": "firewall", "name": "Firewall", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "firewall"}}},
                {"id": "core", "name": "Core", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "core"}}},
                {"id": "collapsed", "name": "Collapsed", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "collapsed_core"}}},
                {"id": "distribution", "name": "Distribution", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "distribution"}}},
                {"id": "aggregation", "name": "Aggregation", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "aggregation"}}},
                {"id": "access", "name": "Access", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "access"}}},
                {"id": "ac", "name": "AC", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "ac"}}},
                {"id": "ap", "name": "AP", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "ap"}}},
                {"id": "server", "name": "Server", "layers": ["physical"],
                 "extensions": {"cn.easytopo.datacom": {"role": "server"}}},
                {"id": "tier-core", "name": "Tier Core", "tier": "core",
                 "layers": ["physical"]},
                {"id": "tier-aggregation", "name": "Tier Aggregation", "tier": "aggregation",
                 "layers": ["physical"]},
                {"id": "tier-access", "name": "Tier Access", "tier": "access",
                 "layers": ["physical"]}
            ],
            "ports": [],
            "links": []
        });
        let package = validate_json(&value);
        let order = |id: &str| {
            let placement = package
                .datacom
                .resolve_level(package.index.node_index(id).unwrap(), Tier::Unknown)
                .unwrap();
            assert_eq!(
                placement.source,
                LevelSource::SolutionRole,
                "{solution}/{id}"
            );
            placement.order
        };

        let gateway = order("gateway");
        assert_eq!(gateway, order("edge"));
        assert_eq!(gateway, order("hub"));
        assert_eq!(gateway, order("cpe"));
        assert!(order("hub") < order("branch"));
        assert!(order("hub") < order("spoke"));
        assert_eq!(order("branch"), order("spoke"));
        assert!(gateway < order("firewall"));
        assert!(order("firewall") < order("core"));
        assert_eq!(order("core"), order("collapsed"));
        assert!(order("core") < order("distribution"));
        assert_eq!(order("distribution"), order("aggregation"));
        assert!(order("aggregation") < order("access"));
        assert!(order("access") < order("ac"));
        assert_eq!(order("ac"), order("ap"));
        assert_eq!(order("ap"), order("server"));

        for (id, tier, expected_order) in [
            ("tier-core", Tier::Core, 0),
            ("tier-aggregation", Tier::Aggregation, 1),
            ("tier-access", Tier::Access, 2),
        ] {
            let placement = package
                .datacom
                .resolve_level(package.index.node_index(id).unwrap(), tier)
                .unwrap();
            assert_eq!(placement.source, LevelSource::BaseTier, "{solution}/{id}");
            assert_eq!(placement.order, expected_order, "{solution}/{id}");
        }
    }
}

#[test]
fn topology_roles_only_map_to_compatible_roles() {
    for (topology, role) in [
        ("spine_leaf", "hub"),
        ("clos", "hub"),
        ("hub_spoke", "spine"),
        ("dual_hub", "spine"),
        ("dual_homing", "spine"),
        ("ring", "leaf"),
    ] {
        let value = json!({
            "schema_version": "1.0",
            "network_id": format!("incompatible-{topology}-{role}"),
            "name": "Incompatible topology role",
            "extensions": {"cn.easytopo.datacom": {"topology": topology}},
            "nodes": [{
                "id": "node",
                "name": "Node",
                "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"role": role}}
            }],
            "ports": [],
            "links": []
        });
        let package = validate_json(&value);
        assert!(
            package.datacom.resolve_level(0, Tier::Unknown).is_none(),
            "{topology} must not map {role}"
        );
    }

    let value = json!({
        "schema_version": "1.0",
        "network_id": "compatible-hub-spoke",
        "name": "Compatible hub spoke",
        "extensions": {"cn.easytopo.datacom": {"topology": "hub_spoke"}},
        "nodes": [
            {"id": "hub", "name": "Hub", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "hub"}}},
            {"id": "spoke", "name": "Spoke", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "spoke"}}},
            {"id": "branch", "name": "Branch", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "branch"}}},
            {"id": "cpe", "name": "CPE", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "cpe"}}}
        ],
        "ports": [],
        "links": []
    });
    let package = validate_json(&value);
    let placements: Vec<_> = (0..4)
        .map(|index| {
            let placement = package.datacom.resolve_level(index, Tier::Unknown).unwrap();
            assert_eq!(placement.source, LevelSource::TopologyRole);
            placement
        })
        .collect();
    assert!(placements[0].order < placements[1].order);
    assert_eq!(placements[1].order, placements[2].order);
    assert_eq!(placements[1].order, placements[3].order);
}

#[test]
fn collapsed_core_and_dual_homing_topologies_resolve_supported_roles() {
    let collapsed = json!({
        "schema_version": "1.0",
        "network_id": "collapsed-core-roles",
        "name": "Collapsed core roles",
        "extensions": {"cn.easytopo.datacom": {"topology": "collapsed_core"}},
        "nodes": [
            {"id": "gateway", "name": "Gateway", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "出口路由器"}}},
            {"id": "edge", "name": "Edge", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "edge"}}},
            {"id": "firewall", "name": "Firewall", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "firewall"}}},
            {"id": "core", "name": "Core", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "核心交换机"}}},
            {"id": "aggregation", "name": "Aggregation", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "汇聚交换机"}}},
            {"id": "access", "name": "Access", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "接入交换机"}}}
        ],
        "ports": [],
        "links": []
    });
    let package = validate_json(&collapsed);
    let datacom = &package.datacom;
    assert_eq!(
        datacom
            .node(package.index.node_index("gateway").unwrap())
            .unwrap()
            .role
            .as_deref(),
        Some("gateway")
    );
    assert_eq!(
        datacom
            .node(package.index.node_index("core").unwrap())
            .unwrap()
            .role
            .as_deref(),
        Some("core")
    );
    let order = |id: &str| {
        let placement = datacom
            .resolve_level(package.index.node_index(id).unwrap(), Tier::Unknown)
            .unwrap();
        assert_eq!(placement.source, LevelSource::TopologyRole, "{id}");
        placement.order
    };
    assert_eq!(order("gateway"), order("edge"));
    assert!(order("gateway") < order("firewall"));
    assert!(order("firewall") < order("core"));
    assert!(order("core") < order("aggregation"));
    assert!(order("aggregation") < order("access"));

    let dual_homing = json!({
        "schema_version": "1.0",
        "network_id": "dual-homing-roles",
        "name": "Dual homing roles",
        "extensions": {"cn.easytopo.datacom": {"topology": "dual_homing"}},
        "nodes": [
            {"id": "p", "name": "P", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "p"}}},
            {"id": "pe", "name": "PE", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "pe"}}},
            {"id": "ce", "name": "CE", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "ce"}}},
            {"id": "hub", "name": "Hub", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "hub"}}},
            {"id": "spoke", "name": "Spoke", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "spoke"}}},
            {"id": "gateway", "name": "Gateway", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "gateway"}}},
            {"id": "firewall", "name": "Firewall", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "firewall"}}},
            {"id": "core", "name": "Core", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "core"}}},
            {"id": "access", "name": "Access", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "access"}}},
            {"id": "spine", "name": "Spine", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"role": "spine"}}}
        ],
        "ports": [],
        "links": []
    });
    let package = validate_json(&dual_homing);
    let order = |id: &str| {
        let placement = package
            .datacom
            .resolve_level(package.index.node_index(id).unwrap(), Tier::Unknown)
            .unwrap();
        assert_eq!(placement.source, LevelSource::TopologyRole, "{id}");
        placement.order
    };
    assert!(order("p") < order("pe"));
    assert!(order("pe") < order("ce"));
    assert!(order("hub") < order("spoke"));
    assert!(order("gateway") < order("firewall"));
    assert!(order("firewall") < order("core"));
    assert!(order("core") < order("access"));
    assert!(package
        .datacom
        .resolve_level(package.index.node_index("spine").unwrap(), Tier::Unknown)
        .is_none());
}

#[test]
fn compound_device_types_supply_domain_hints_only_without_explicit_domains() {
    let value = json!({
        "schema_version": "1.0",
        "network_id": "compound-device-domains",
        "name": "Compound device domains",
        "extensions": {"cn.easytopo.datacom": {}},
        "nodes": [
            {"id": "core", "name": "Core", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"device_type": "核心网 路由器"}}},
            {"id": "access-switch", "name": "Access Switch", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"device_type": "接入网 交换机"}}},
            {"id": "access", "name": "Access", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {
                 "device_type": "接入网 交换机", "domain": "广域网"
             }}},
            {"id": "access-router", "name": "Access Router", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {
                 "device_type": "接入网 路由器", "domain": "自定义域"
             }}}
        ],
        "ports": [],
        "links": []
    });
    let package = validate_json(&value);
    let datacom = &package.datacom;

    let core = datacom
        .node(package.index.node_index("core").unwrap())
        .unwrap();
    assert_eq!(core.device_type.as_deref(), Some("router"));
    assert_eq!(core.domain.as_deref(), Some("core_network"));

    let access_switch = datacom
        .node(package.index.node_index("access-switch").unwrap())
        .unwrap();
    assert_eq!(access_switch.device_type.as_deref(), Some("switch"));
    assert_eq!(access_switch.domain.as_deref(), Some("access_network"));

    let access = datacom
        .node(package.index.node_index("access").unwrap())
        .unwrap();
    assert_eq!(access.device_type.as_deref(), Some("switch"));
    assert_eq!(access.domain.as_deref(), Some("wan"));

    let access_router = datacom
        .node(package.index.node_index("access-router").unwrap())
        .unwrap();
    assert_eq!(access_router.device_type.as_deref(), Some("router"));
    assert_eq!(access_router.domain.as_deref(), Some("自定义域"));
}

#[test]
fn parses_declared_facts_and_applies_layout_priority() {
    let value = json!({
        "schema_version": "1.0",
        "network_id": "datacom-campus",
        "name": "Datacom campus",
        "extensions": {
            "cn.easytopo.datacom": {
                "solution": "园区网",
                "topology": "Spine Leaf",
                "domain": "Campus",
                "levels": [
                    {"id": "fabric", "name": "Fabric", "order": 0, "roles": ["Super-Spine", "Spine"]},
                    {"id": "edge", "name": "边缘接入", "order": 20, "roles": ["Leaf"]}
                ]
            }
        },
        "nodes": [
            {
                "id": "n1", "name": "N1", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {
                    "device_type": "S",
                    "domain": "核心网络",
                    "site": " 北区 ",
                    "model": " R8 ",
                    "role": "Super-Spine",
                    "roles": ["SPINE", "Super Spine", "Border-Leaf", "custom-role"]
                }}
            },
            {
                "id": "n2", "name": "N2", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {
                    "device_type": "CE",
                    "role": "CE",
                    "level": "edge",
                    "redundancy": {
                        "group_id": "ha-1",
                        "scope": "vrid-10",
                        "protocol": "VRRPv3",
                        "mode": "Master-Backup",
                        "state": "Master",
                        "control_role": "Primary"
                    }
                }}
            },
            {
                "id": "n3", "name": "N3", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {
                    "role": "Super-Spine",
                    "level": "edge"
                }}
            },
            {
                "id": "n4", "name": "N4", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"role": "Leaf"}}
            },
            {
                "id": "n5", "name": "N5", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"role": "Hub"}}
            },
            {"id": "n6", "name": "N6", "tier": "access", "layers": ["physical"]},
            {
                "id": "n7", "name": "N7", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {
                    "device_type": " Quantum-GW ",
                    "role": "mystery-role",
                    "domain": "量子域"
                }}
            }
        ],
        "ports": [
            {
                "id": "p1", "node_id": "n1", "name": "P1",
                "extensions": {"cn.easytopo.datacom": {
                    "kind": " 100GE ",
                    "mode": " trunk ",
                    "speed_mbps": 100000,
                    "description": " 上联口 "
                }}
            },
            {"id": "p2", "node_id": "n2", "name": "P2"},
            {"id": "p3", "node_id": "n3", "name": "P3"}
        ],
        "links": [
            {
                "id": "l1", "layer": "physical", "source_port": "p1", "target_port": "p2",
                "direction": "both",
                "extensions": {"cn.easytopo.datacom": {
                    "kind": "Peer-Link",
                    "plane": "Underlay",
                    "protocol": "OSPFv2",
                    "protection": "Primary",
                    "bundle_id": " bundle-1 ",
                    "bandwidth_mbps": 400000,
                    "vlan_id": 100,
                    "vni": 50000,
                    "vrf": " blue "
                }}
            },
            {
                "id": "l2", "layer": "physical", "source_port": "p2", "target_port": "p3",
                "direction": "both",
                "extensions": {"cn.easytopo.datacom": {"kind": "heartbeat"}}
            }
        ]
    });

    let package = validate_json(&value);
    assert_eq!(package.diagnostics.error_count, 0);
    let datacom = &package.datacom;
    assert!(datacom.has_data());
    assert_eq!(datacom.solution.as_deref(), Some("campus"));
    assert_eq!(datacom.topology.as_deref(), Some("spine_leaf"));
    assert_eq!(datacom.domain.as_deref(), Some("campus"));
    assert_eq!(datacom.issue_count, 0);
    assert!(datacom.issues.is_empty());

    assert_eq!(datacom.levels.len(), 2);
    assert_eq!(datacom.levels[0].roles, vec!["super_spine", "spine"]);
    assert_eq!(datacom.levels[1].order, 20);

    let n1 = datacom
        .node(package.index.node_index("n1").unwrap())
        .unwrap();
    assert_eq!(n1.device_type.as_deref(), Some("s_switch"));
    assert_eq!(n1.role.as_deref(), Some("super_spine"));
    assert_eq!(n1.roles, vec!["spine", "border_leaf", "custom-role"]);
    assert_eq!(n1.domain.as_deref(), Some("core_network"));
    assert_eq!(n1.site.as_deref(), Some("北区"));
    assert_eq!(n1.model.as_deref(), Some("R8"));
    assert_eq!(
        n1.all_roles().collect::<Vec<_>>(),
        vec!["super_spine", "spine", "border_leaf", "custom-role"]
    );

    let n2 = datacom
        .node(package.index.node_index("n2").unwrap())
        .unwrap();
    assert_eq!(n2.device_type.as_deref(), Some("ce_switch"));
    assert_eq!(n2.role.as_deref(), Some("ce"));
    let membership = &n2.redundancy[0];
    assert_eq!(membership.protocol.as_deref(), Some("vrrp"));
    assert_eq!(membership.mode, "active_standby");
    assert_eq!(membership.state.as_deref(), Some("active"));
    assert_eq!(membership.control_role.as_deref(), Some("primary"));
    assert_eq!(datacom.redundancy_members("ha-1", Some("vrid-10")), &[1]);
    assert!(datacom.redundancy_members("ha-1", None).is_empty());
    let group = datacom.redundancy_group("ha-1", Some("vrid-10")).unwrap();
    assert_eq!(group.mode.as_deref(), Some("active_standby"));
    assert!(!group.ambiguous);

    let n7 = datacom
        .node(package.index.node_index("n7").unwrap())
        .unwrap();
    assert_eq!(n7.device_type.as_deref(), Some("Quantum-GW"));
    assert_eq!(n7.role.as_deref(), Some("mystery-role"));
    assert_eq!(n7.domain.as_deref(), Some("量子域"));
    assert_eq!(
        device_category(n7.device_type.as_deref().unwrap()),
        DeviceCategory::Unknown
    );

    let p1 = datacom
        .port(package.index.port_index("p1").unwrap())
        .unwrap();
    assert_eq!(p1.kind.as_deref(), Some("100GE"));
    assert_eq!(p1.mode.as_deref(), Some("trunk"));
    assert_eq!(p1.speed_mbps, Some(100000.0));
    assert_eq!(p1.description.as_deref(), Some("上联口"));

    let l1 = datacom
        .link(package.index.link_index("l1").unwrap())
        .unwrap();
    assert_eq!(l1.kind.as_deref(), Some("peer_link"));
    assert_eq!(l1.plane.as_deref(), Some("underlay"));
    assert_eq!(l1.protocol.as_deref(), Some("ospf"));
    assert_eq!(l1.protection.as_deref(), Some("primary"));
    assert_eq!(l1.bundle_id.as_deref(), Some("bundle-1"));
    assert_eq!(l1.bandwidth_mbps, Some(400000.0));
    assert_eq!(l1.vlan_id, Some(100));
    assert_eq!(l1.vni, Some(50000));
    assert_eq!(l1.vrf.as_deref(), Some("blue"));
    assert!(!l1.is_control_only());
    let l2 = datacom
        .link(package.index.link_index("l2").unwrap())
        .unwrap();
    assert!(l2.is_control_only());
    assert!(datacom.link(2).is_none());

    let placement = datacom.resolve_level(0, Tier::Unknown).unwrap();
    assert_eq!(placement.order, 0);
    assert_eq!(placement.name, "Fabric");
    assert_eq!(placement.level_id, Some("fabric"));
    assert_eq!(placement.source, LevelSource::CustomRoles);

    let placement = datacom.resolve_level(2, Tier::Unknown).unwrap();
    assert_eq!(placement.order, 20);
    assert_eq!(placement.level_id, Some("edge"));
    assert_eq!(placement.source, LevelSource::Explicit);

    let placement = datacom.resolve_level(3, Tier::Unknown).unwrap();
    assert_eq!(placement.name, "边缘接入");
    assert_eq!(placement.source, LevelSource::CustomRoles);

    let placement = datacom.resolve_level(4, Tier::Access).unwrap();
    assert_eq!(placement.order, 0);
    assert_eq!(placement.name, "中心节点");
    assert_eq!(placement.source, LevelSource::SolutionRole);

    let placement = datacom.resolve_level(5, Tier::Access).unwrap();
    assert_eq!(placement.order, 2);
    assert_eq!(placement.name, "接入层");
    assert_eq!(placement.source, LevelSource::BaseTier);
    assert!(datacom.resolve_level(5, Tier::Unknown).is_none());
}

#[test]
fn legacy_packages_round_trip_without_datacom_allocations_or_loss() {
    let value = json!({
        "schema_version": "1.0",
        "network_id": "legacy",
        "name": "Legacy",
        "extensions": {"com.example.legacy": {"preserve": true}},
        "nodes": [{
            "id": "n1", "name": "N1", "layers": ["physical"],
            "extensions": {"com.example.vendor": {"model": "R8", "nested": {"x": 1}}}
        }],
        "ports": [],
        "links": []
    });
    let package = validate_json(&value);
    assert!(!package.datacom.has_data());
    assert!(package.datacom.issues.is_empty());
    assert_eq!(package.datacom.issue_count(), 0);
    assert!(package.datacom.solution.is_none());
    assert!(package.datacom.node(0).is_none());
    assert_eq!(
        package.snapshot.extensions["com.example.legacy"],
        value["extensions"]["com.example.legacy"]
    );
    assert_eq!(
        package.snapshot.nodes[0].extensions["com.example.vendor"],
        value["nodes"][0]["extensions"]["com.example.vendor"]
    );

    let saved = serde_json::to_value(package.snapshot.as_ref()).unwrap();
    let reloaded = validate_json(&saved);
    assert_eq!(reloaded.snapshot.extensions, package.snapshot.extensions);
    assert_eq!(
        reloaded.snapshot.nodes[0].extensions,
        package.snapshot.nodes[0].extensions
    );
    assert!(!reloaded.datacom.has_data());
    assert!(std::sync::Arc::ptr_eq(&package.datacom, &reloaded.datacom));
}

#[test]
fn vlan_and_vni_ranges_are_enforced_without_mutating_snapshot_extensions() {
    let value = json!({
        "schema_version": "1.0",
        "network_id": "business-identifier-ranges",
        "name": "Business identifier ranges",
        "nodes": [
            {"id": "n1", "name": "N1", "layers": ["physical"]},
            {"id": "n2", "name": "N2", "layers": ["physical"]}
        ],
        "ports": [
            {"id": "p1", "node_id": "n1", "name": "P1"},
            {"id": "p2", "node_id": "n2", "name": "P2"}
        ],
        "links": [
            {"id": "min", "layer": "physical", "source_port": "p1", "target_port": "p2",
             "direction": "both", "extensions": {"cn.easytopo.datacom": {
                 "kind": "routed", "vlan_id": 1, "vni": 0
             }}},
            {"id": "max", "layer": "physical", "source_port": "p1", "target_port": "p2",
             "direction": "both", "extensions": {"cn.easytopo.datacom": {
                 "kind": "routed", "vlan_id": 4094, "vni": 16777215
             }}},
            {"id": "vlan-zero", "layer": "physical", "source_port": "p1", "target_port": "p2",
             "direction": "both", "extensions": {"cn.easytopo.datacom": {
                 "kind": "routed", "vlan_id": 0, "vni": 1
             }}},
            {"id": "vlan-too-large", "layer": "physical", "source_port": "p1", "target_port": "p2",
             "direction": "both", "extensions": {"cn.easytopo.datacom": {
                 "kind": "routed", "vlan_id": 4095, "vni": 1
             }}},
            {"id": "vni-too-large", "layer": "physical", "source_port": "p1", "target_port": "p2",
             "direction": "both", "extensions": {"cn.easytopo.datacom": {
                 "kind": "routed", "vlan_id": 100, "vni": 16777216
             }}},
            {"id": "vni-over-u32", "layer": "physical", "source_port": "p1", "target_port": "p2",
             "direction": "both", "extensions": {"cn.easytopo.datacom": {
                 "kind": "routed", "vlan_id": 100, "vni": 4294967296_u64
             }}}
        ]
    });
    let package = validate_json(&value);
    assert_eq!(package.diagnostics.error_count, 0);
    let datacom = &package.datacom;

    let min = datacom.link(0).unwrap();
    assert_eq!(min.vlan_id, Some(1));
    assert_eq!(min.vni, Some(0));
    let max = datacom.link(1).unwrap();
    assert_eq!(max.vlan_id, Some(4_094));
    assert_eq!(max.vni, Some(16_777_215));

    let vlan_zero = datacom.link(2).unwrap();
    assert_eq!(vlan_zero.vlan_id, None);
    assert_eq!(vlan_zero.vni, Some(1));
    let vlan_too_large = datacom.link(3).unwrap();
    assert_eq!(vlan_too_large.vlan_id, None);
    assert_eq!(vlan_too_large.vni, Some(1));
    let vni_too_large = datacom.link(4).unwrap();
    assert_eq!(vni_too_large.vlan_id, Some(100));
    assert_eq!(vni_too_large.vni, None);
    let vni_over_u32 = datacom.link(5).unwrap();
    assert_eq!(vni_over_u32.vlan_id, Some(100));
    assert_eq!(vni_over_u32.vni, None);

    assert_eq!(datacom.issue_count(), 4);
    assert_eq!(datacom.issues.len(), 4);
    let expected_paths = [
        "/links/2/extensions/cn.easytopo.datacom/vlan_id",
        "/links/3/extensions/cn.easytopo.datacom/vlan_id",
        "/links/4/extensions/cn.easytopo.datacom/vni",
        "/links/5/extensions/cn.easytopo.datacom/vni",
    ];
    for (issue, expected_path) in datacom.issues.iter().zip(expected_paths) {
        assert_eq!(issue.kind, DatacomIssueKind::InvalidField);
        assert_eq!(issue.path, expected_path);
    }

    for (index, original) in value["links"].as_array().unwrap().iter().enumerate() {
        assert_eq!(
            package.snapshot.links[index].extensions["cn.easytopo.datacom"],
            original["extensions"]["cn.easytopo.datacom"]
        );
    }
}

#[test]
fn malformed_optional_metadata_degrades_with_bounded_chinese_issues() {
    let root_extension = json!({
        "solution": 42,
        "levels": [
            {"id": "ok", "name": "首层", "order": 0, "roles": ["Spine"]},
            {"id": "ok", "name": "冲突层", "order": 1, "roles": ["Leaf"]},
            {"id": "ok", "name": "首层", "order": 0, "roles": ["spine"]},
            {"id": "bad-role-shape", "name": "角色损坏", "order": 2, "roles": "spine"},
            {"id": "bad-order", "name": "顺序损坏", "order": -1},
            "not-an-object"
        ]
    });
    let node_extension = json!({
        "device_type": 7,
        "domain": "   ",
        "site": " 站点 ",
        "model": " M1 ",
        "level": "missing-level",
        "roles": "spine",
        "redundancy": [
            12,
            {"scope": "missing-group", "mode": "active_standby"},
            {"group_id": "g", "mode": 9, "state": "active"}
        ]
    });
    let value = json!({
        "schema_version": "1.0",
        "network_id": "corrupt-optional",
        "name": "Corrupt optional metadata",
        "extensions": {"cn.easytopo.datacom": root_extension},
        "nodes": [{
            "id": "n1", "name": "N1", "layers": ["physical"],
            "extensions": {"cn.easytopo.datacom": node_extension}
        }],
        "ports": [{
            "id": "p1", "node_id": "n1", "name": "P1",
            "extensions": {"cn.easytopo.datacom": {
                "kind": "   ", "speed_mbps": -1
            }}
        }, {
            "id": "p2", "node_id": "n1", "name": "P2"
        }],
        "links": [{
            "id": "bad-link",
            "layer": "physical",
            "source_port": "p1",
            "target_port": "p2",
            "direction": "both",
            "extensions": {"cn.easytopo.datacom": {
                "kind": 5,
                "plane": false,
                "protocol": [],
                "protection": null,
                "bundle_id": "   ",
                "bandwidth_mbps": "1G",
                "vlan_id": -1,
                "vni": 1.5,
                "vrf": true
            }}
        }]
    });

    let package = validate_json(&value);
    assert_eq!(package.diagnostics.error_count, 0);
    assert!(package.datacom.has_data());
    assert_eq!(
        package.snapshot.extensions["cn.easytopo.datacom"],
        value["extensions"]["cn.easytopo.datacom"]
    );
    assert_eq!(
        package.snapshot.nodes[0].extensions["cn.easytopo.datacom"],
        node_extension
    );
    assert_eq!(package.datacom.levels.len(), 2);
    assert!(package.datacom.levels[1].roles.is_empty());
    assert_eq!(
        package.datacom.node(0).unwrap().level.as_deref(),
        Some("missing-level")
    );
    assert_eq!(
        package.datacom.node(0).unwrap().site.as_deref(),
        Some("站点")
    );
    assert_eq!(
        package.datacom.node(0).unwrap().model.as_deref(),
        Some("M1")
    );
    assert!(!package.snapshot.nodes.is_empty());
    let membership = &package.datacom.node(0).unwrap().redundancy[0];
    assert_eq!(membership.group_id, "g");
    assert_eq!(membership.mode, "unknown");
    assert!(package.datacom.link(0).is_none());
    assert!(package.datacom.port(0).is_none());

    let kinds: Vec<DatacomIssueKind> = package
        .datacom
        .issues
        .iter()
        .map(|issue| issue.kind)
        .collect();
    assert!(kinds.contains(&DatacomIssueKind::InvalidField));
    assert!(kinds.contains(&DatacomIssueKind::LevelConflict));
    assert!(kinds.contains(&DatacomIssueKind::DuplicateLevel));
    assert!(kinds.contains(&DatacomIssueKind::UnknownLevel));
    assert_eq!(package.datacom.issue_count, package.datacom.issues.len());
    assert!(package.datacom.issues.iter().all(|issue| {
        issue
            .message
            .chars()
            .any(|character| ('\u{4e00}'..='\u{9fff}').contains(&character))
            && issue.path.starts_with('/')
            && issue.path.len() <= 512
            && issue.message.len() <= 512
    }));
    assert!(package
        .datacom
        .issues
        .iter()
        .any(|issue| { issue.path == "/nodes/0/extensions/cn.easytopo.datacom/level" }));
}

#[test]
fn redundancy_contexts_keep_ha_logical_and_detect_ambiguity() {
    let memberships = |prefix: &str| {
        let (vlan10_state, vlan10_role, vlan20_state, vlan20_role) = if prefix == "a" {
            ("active", "primary", "standby", "secondary")
        } else {
            ("standby", "secondary", "active", "primary")
        };
        json!([
            {
                "group_id": "vrrp-instance", "scope": "vlan10", "protocol": "vrrp",
                "mode": "active_standby", "state": vlan10_state, "control_role": vlan10_role
            },
            {
                "group_id": "vrrp-instance", "scope": "vlan20", "protocol": "vrrp",
                "mode": "active_standby", "state": vlan20_state, "control_role": vlan20_role
            }
        ])
    };
    let value = json!({
        "schema_version": "1.0",
        "network_id": "redundancy",
        "name": "Redundancy",
        "extensions": {"cn.easytopo.datacom": {"solution": "campus"}},
        "nodes": [
            {
                "id": "vrrp-a", "name": "VRRP A", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {
                    "device_type": "router",
                    "redundancy": memberships("a")
                }}
            },
            {
                "id": "vrrp-b", "name": "VRRP B", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {
                    "device_type": "router",
                    "redundancy": memberships("b")
                }}
            },
            {
                "id": "mlag-a", "name": "MLAG A", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"redundancy": {
                    "group_id": "mlag-1", "scope": "peer", "protocol": "mlag",
                    "mode": "active_active", "state": "active", "control_role": "primary"
                }}}
            },
            {
                "id": "mlag-b", "name": "MLAG B", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"redundancy": {
                    "group_id": "mlag-1", "scope": "peer", "protocol": "mlag",
                    "mode": "active_active", "state": "active", "control_role": "secondary"
                }}}
            },
            {
                "id": "cluster-a", "name": "Cluster A", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"redundancy": {
                    "group_id": "cluster-1", "mode": "cluster"
                }}}
            },
            {
                "id": "cluster-b", "name": "Cluster B", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"redundancy": {
                    "group_id": "cluster-1", "mode": "cluster"
                }}}
            },
            {
                "id": "stack-a", "name": "Stack A", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"redundancy": {
                    "group_id": "stack-1", "mode": "stack", "state": "member"
                }}}
            },
            {
                "id": "stack-b", "name": "Stack B", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"redundancy": {
                    "group_id": "stack-1", "mode": "stack", "state": "member"
                }}}
            },
            {
                "id": "multi-a", "name": "Multi A", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"redundancy": {
                    "group_id": "multi", "mode": "active_standby", "state": "active"
                }}}
            },
            {
                "id": "multi-b", "name": "Multi B", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"redundancy": {
                    "group_id": "multi", "mode": "active_standby", "state": "active"
                }}}
            },
            {
                "id": "mode-a", "name": "Mode A", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"redundancy": {
                    "group_id": "mixed-mode", "mode": "active_standby", "state": "active"
                }}}
            },
            {
                "id": "mode-b", "name": "Mode B", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"redundancy": {
                    "group_id": "mixed-mode", "mode": "active_active", "state": "active"
                }}}
            },
            {
                "id": "conflict-a", "name": "Conflict A", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"redundancy": {
                    "group_id": "contradictory", "mode": "active_standby",
                    "state": "active", "control_role": "secondary"
                }}}
            },
            {
                "id": "conflict-b", "name": "Conflict B", "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"redundancy": {
                    "group_id": "contradictory", "mode": "active_standby",
                    "state": "standby", "control_role": "primary"
                }}}
            }
        ],
        "ports": [],
        "links": []
    });

    let package = validate_json(&value);
    let datacom = &package.datacom;
    assert!(package.snapshot.links.is_empty());
    assert!((0..value["nodes"].as_array().unwrap().len() as u32)
        .all(|index| datacom.link(index).is_none()));

    assert_eq!(
        datacom.redundancy_members("vrrp-instance", Some("vlan10")),
        &[0, 1]
    );
    assert_eq!(
        datacom.redundancy_members("vrrp-instance", Some("vlan20")),
        &[0, 1]
    );
    assert!(datacom.redundancy_members("vrrp-instance", None).is_empty());
    let vlan10 = datacom
        .redundancy_group("vrrp-instance", Some("vlan10"))
        .unwrap();
    assert_eq!(vlan10.mode.as_deref(), Some("active_standby"));
    assert!(!vlan10.ambiguous);
    let vlan20 = datacom
        .redundancy_group("vrrp-instance", Some("vlan20"))
        .unwrap();
    assert!(!vlan20.ambiguous);

    let vrrp_a = datacom.node(0).unwrap();
    assert_eq!(vrrp_a.redundancy.len(), 2);
    assert_eq!(vrrp_a.redundancy[0].state.as_deref(), Some("active"));
    assert_eq!(vrrp_a.redundancy[1].state.as_deref(), Some("standby"));
    let vrrp_b = datacom.node(1).unwrap();
    assert_eq!(vrrp_b.redundancy[0].state.as_deref(), Some("standby"));
    assert_eq!(vrrp_b.redundancy[1].state.as_deref(), Some("active"));

    let mlag = datacom.redundancy_group("mlag-1", Some("peer")).unwrap();
    assert_eq!(mlag.mode.as_deref(), Some("active_active"));
    assert_eq!(mlag.members, vec![2, 3]);
    assert!(!mlag.ambiguous);
    let cluster = datacom.redundancy_group("cluster-1", None).unwrap();
    assert_eq!(cluster.mode.as_deref(), Some("cluster"));
    assert_eq!(cluster.members, vec![4, 5]);
    assert!(!cluster.ambiguous);
    let stack = datacom.redundancy_group("stack-1", None).unwrap();
    assert_eq!(stack.mode.as_deref(), Some("stack"));
    assert_eq!(stack.members, vec![6, 7]);
    assert!(!stack.ambiguous);

    let multi = datacom.redundancy_group("multi", None).unwrap();
    assert_eq!(multi.mode.as_deref(), Some("active_standby"));
    assert!(multi.ambiguous);
    let mixed = datacom.redundancy_group("mixed-mode", None).unwrap();
    assert!(mixed.mode.is_none());
    assert!(mixed.ambiguous);
    let contradictory = datacom.redundancy_group("contradictory", None).unwrap();
    assert_eq!(contradictory.mode.as_deref(), Some("active_standby"));
    assert!(contradictory.ambiguous);
    assert!(datacom
        .issues
        .iter()
        .any(|issue| issue.kind == DatacomIssueKind::MultiplePrimary));
    assert!(datacom
        .issues
        .iter()
        .any(|issue| issue.kind == DatacomIssueKind::RedundancyConflict));
}

#[test]
fn redundancy_detects_unknown_mode_and_protocol_conflicts_at_the_member_entry() {
    let value = json!({
        "schema_version": "1.0",
        "network_id": "redundancy-conflicts",
        "name": "Redundancy conflicts",
        "extensions": {"cn.easytopo.datacom": {}},
        "nodes": [
            {"id": "unknown-a", "name": "Unknown A", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"redundancy": {
                 "group_id": "unknown-mode", "protocol": "VRRP",
                 "mode": "vendor-a", "state": "active"
             }}}},
            {"id": "unknown-b", "name": "Unknown B", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"redundancy": {
                 "group_id": "unknown-mode", "protocol": "VRRP",
                 "mode": "vendor-b", "state": "active"
             }}}},
            {"id": "alias-a", "name": "Alias A", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"redundancy": {
                 "group_id": "unknown-alias", "mode": "未知"
             }}}},
            {"id": "alias-b", "name": "Alias B", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"redundancy": {
                 "group_id": "unknown-alias", "mode": "unspecified"
             }}}},
            {"id": "protocol-a", "name": "Protocol A", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"redundancy": {
                 "group_id": "protocol-conflict", "protocol": "VRRP",
                 "mode": "active_standby", "state": "active"
             }}}},
            {"id": "protocol-b", "name": "Protocol B", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"redundancy": {
                 "group_id": "protocol-conflict", "protocol": "HRP",
                 "mode": "active_standby", "state": "standby"
             }}}},
            {"id": "normalized-a", "name": "Normalized A", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"redundancy": {
                 "group_id": "protocol-alias", "protocol": "VRRP",
                 "mode": "active_standby", "state": "active"
             }}}},
            {"id": "normalized-b", "name": "Normalized B", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"redundancy": {
                 "group_id": "protocol-alias", "protocol": "VRRPv3",
                 "mode": "active_standby", "state": "standby"
             }}}},
            {"id": "partial-a", "name": "Partial A", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"redundancy": {
                 "group_id": "protocol-partial", "protocol": "VRRP",
                 "mode": "active_standby", "state": "active"
             }}}},
            {"id": "partial-b", "name": "Partial B", "layers": ["physical"],
             "extensions": {"cn.easytopo.datacom": {"redundancy": {
                 "group_id": "protocol-partial",
                 "mode": "active_standby", "state": "standby"
             }}}}
        ],
        "ports": [],
        "links": []
    });
    let package = validate_json(&value);
    let datacom = &package.datacom;

    let unknown_mode = datacom.redundancy_group("unknown-mode", None).unwrap();
    assert!(unknown_mode.mode.is_none());
    assert!(unknown_mode.ambiguous);

    let unknown_alias = datacom.redundancy_group("unknown-alias", None).unwrap();
    assert_eq!(unknown_alias.mode.as_deref(), Some("unknown"));
    assert!(!unknown_alias.ambiguous);

    let protocol_conflict = datacom.redundancy_group("protocol-conflict", None).unwrap();
    assert_eq!(protocol_conflict.mode.as_deref(), Some("active_standby"));
    assert!(protocol_conflict.ambiguous);

    let protocol_alias = datacom.redundancy_group("protocol-alias", None).unwrap();
    assert!(!protocol_alias.ambiguous);

    let protocol_partial = datacom.redundancy_group("protocol-partial", None).unwrap();
    assert!(!protocol_partial.ambiguous);

    let unknown_b_path = format!(
        "/nodes/{}/extensions/cn.easytopo.datacom/redundancy",
        package.index.node_index("unknown-b").unwrap()
    );
    let protocol_b_path = format!(
        "/nodes/{}/extensions/cn.easytopo.datacom/redundancy",
        package.index.node_index("protocol-b").unwrap()
    );
    assert!(datacom.issues.iter().any(|issue| {
        issue.kind == DatacomIssueKind::RedundancyConflict && issue.path == unknown_b_path
    }));
    assert!(datacom.issues.iter().any(|issue| {
        issue.kind == DatacomIssueKind::RedundancyConflict && issue.path == protocol_b_path
    }));
}

#[test]
fn issue_details_are_capped_while_total_count_is_exact() {
    let node_count = 1_024;
    let nodes: Vec<Value> = (0..node_count)
        .map(|index| {
            json!({
                "id": format!("n{index}"),
                "name": format!("Node {index}"),
                "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {"device_type": 1}}
            })
        })
        .collect();
    let value = json!({
        "schema_version": "1.0",
        "network_id": "issue-cap",
        "name": "Issue cap",
        "extensions": {"cn.easytopo.datacom": {}},
        "nodes": nodes,
        "ports": [],
        "links": []
    });

    let package = validate_json(&value);
    assert_eq!(package.datacom.issue_count, node_count);
    assert_eq!(package.datacom.issue_count(), node_count);
    assert_eq!(package.datacom.issues.len(), DATACOM_ISSUE_LIMIT);
    assert!(package
        .datacom
        .issues
        .iter()
        .all(|issue| issue.kind == DatacomIssueKind::InvalidField));
}

#[test]
fn cancellation_during_datacom_extraction_is_reported_as_datacom_stage() {
    let nodes: Vec<Value> = (0..1_024)
        .map(|index| {
            json!({
                "id": format!("n{index}"),
                "name": format!("Node {index}"),
                "layers": ["physical"],
                "extensions": {"cn.easytopo.datacom": {
                    "role": "spine",
                    "site": "s"
                }}
            })
        })
        .collect();
    let value = json!({
        "schema_version": "1.0",
        "network_id": "cancel-datacom",
        "name": "Cancel datacom",
        "extensions": {"cn.easytopo.datacom": {"solution": "campus"}},
        "nodes": nodes,
        "ports": [],
        "links": []
    });
    let bytes = serde_json::to_vec(&value).unwrap();

    let baseline_calls = AtomicUsize::new(0);
    let baseline = || {
        baseline_calls.fetch_add(1, Ordering::SeqCst);
        false
    };
    let package = validate_bytes(&bytes, &Limits::default(), &baseline).unwrap();
    assert!(package.datacom.has_data());
    let total_calls = baseline_calls.load(Ordering::SeqCst);
    assert!(total_calls > 2);

    let cancel_calls = AtomicUsize::new(0);
    let cancel = || cancel_calls.fetch_add(1, Ordering::SeqCst) >= total_calls.saturating_sub(2);
    let diagnostics = validate_bytes(&bytes, &Limits::default(), &cancel).unwrap_err();
    assert_eq!(diagnostics.records.len(), 1);
    assert_eq!(
        diagnostics.records[0].code,
        topo_core::DiagnosticCode::Cancel
    );
    assert!(diagnostics.records[0]
        .entry
        .as_deref()
        .unwrap()
        .contains("stage=datacom"));
}

#[test]
fn cancellation_during_large_level_roles_is_reported_as_datacom_stage() {
    let roles: Vec<Value> = (0..1_024)
        .map(|index| Value::String(format!("role-{index}")))
        .collect();
    let value = json!({
        "schema_version": "1.0",
        "network_id": "cancel-level-roles",
        "name": "Cancel level roles",
        "extensions": {"cn.easytopo.datacom": {
            "levels": [{
                "id": "many-roles",
                "name": "Many roles",
                "order": 0,
                "roles": roles
            }]
        }},
        "nodes": [],
        "ports": [],
        "links": []
    });
    let bytes = serde_json::to_vec(&value).unwrap();

    let baseline_calls = AtomicUsize::new(0);
    let baseline = || {
        baseline_calls.fetch_add(1, Ordering::SeqCst);
        false
    };
    let package = validate_bytes(&bytes, &Limits::default(), &baseline).unwrap();
    assert_eq!(package.datacom.levels[0].roles.len(), 1_024);
    let total_calls = baseline_calls.load(Ordering::SeqCst);
    assert!(total_calls > 8);

    let cancel_calls = AtomicUsize::new(0);
    let cancel = || cancel_calls.fetch_add(1, Ordering::SeqCst) >= total_calls.saturating_sub(2);
    let diagnostics = validate_bytes(&bytes, &Limits::default(), &cancel).unwrap_err();
    assert_eq!(diagnostics.records.len(), 1);
    assert_eq!(
        diagnostics.records[0].code,
        topo_core::DiagnosticCode::Cancel
    );
    assert!(diagnostics.records[0]
        .entry
        .as_deref()
        .unwrap()
        .contains("stage=datacom"));
}
