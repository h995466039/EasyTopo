use std::borrow::Cow;
use std::cmp::Ordering;

use serde::Serialize;

struct Term {
    code: &'static str,
    label: &'static str,
    aliases: &'static [&'static str],
}

const SOLUTIONS: &[Term] = &[
    Term {
        code: "campus",
        label: "园区网",
        aliases: &["campus_network", "园区", "园区网", "园区网络"],
    },
    Term {
        code: "campus_fabric",
        label: "园区 Fabric",
        aliases: &["campusfabric", "园区fabric"],
    },
    Term {
        code: "data_center",
        label: "数据中心",
        aliases: &[
            "datacenter",
            "dc",
            "data_center_network",
            "数据中心",
            "数据中心网络",
        ],
    },
    Term {
        code: "evpn",
        label: "EVPN",
        aliases: &["evpn_network", "evpn_fabric"],
    },
    Term {
        code: "vxlan",
        label: "VXLAN",
        aliases: &["vxlan_network", "vxlan_fabric"],
    },
    Term {
        code: "evpn_vxlan",
        label: "EVPN/VXLAN",
        aliases: &["evpnvxlan", "evpn_vxlan_fabric", "evpn云网"],
    },
    Term {
        code: "sd_wan",
        label: "SD-WAN",
        aliases: &[
            "sdwan",
            "software_defined_wan",
            "软件定义广域网",
            "软件定义广域",
        ],
    },
    Term {
        code: "mpls_l3vpn",
        label: "MPLS L3VPN",
        aliases: &[
            "l3vpn",
            "mpls_vpn",
            "mpls_l3_vpn",
            "mpls三层vpn",
            "mpls三层网络",
        ],
    },
    Term {
        code: "ip_bearer",
        label: "IP 承载网",
        aliases: &[
            "bearer",
            "bearer_network",
            "ip_bearer_network",
            "ip承载网",
            "ip承载",
        ],
    },
    Term {
        code: "wan",
        label: "广域网",
        aliases: &["wide_area_network", "广域", "广域网"],
    },
    Term {
        code: "branch",
        label: "分支网",
        aliases: &[
            "branch_network",
            "branches",
            "分支",
            "分支网",
            "分支机构",
            "分支网络",
        ],
    },
    Term {
        code: "security_edge",
        label: "安全边界",
        aliases: &[
            "security",
            "edge_security",
            "安全边缘",
            "安全边界",
            "边界安全",
        ],
    },
    Term {
        code: "wlan",
        label: "无线局域网",
        aliases: &[
            "wireless_lan",
            "wifi",
            "wlan_network",
            "无线",
            "无线网",
            "无线局域网",
            "wifi网",
        ],
    },
    Term {
        code: "metro",
        label: "城域网",
        aliases: &[
            "metro_network",
            "man",
            "metropolitan_area_network",
            "城域",
            "城域网",
        ],
    },
];

const TOPOLOGIES: &[Term] = &[
    Term {
        code: "hierarchical",
        label: "分层拓扑",
        aliases: &[
            "hierarchy",
            "layered",
            "tiered",
            "分层",
            "分层网络",
            "三层架构",
        ],
    },
    Term {
        code: "collapsed_core",
        label: "核心汇聚简化",
        aliases: &[
            "collapsed",
            "folded_core",
            "核心汇聚",
            "核心汇聚简化",
            "简化核心",
            "折叠核心",
        ],
    },
    Term {
        code: "spine_leaf",
        label: "Spine-Leaf",
        aliases: &["spineleaf", "脊叶", "脊柱叶", "spine和leaf"],
    },
    Term {
        code: "clos",
        label: "Clos",
        aliases: &["clos_fabric"],
    },
    Term {
        code: "hub_spoke",
        label: "Hub-Spoke",
        aliases: &[
            "hubspoke",
            "star",
            "hub_and_spoke",
            "星型",
            "中心辐射",
            "辐射型",
        ],
    },
    Term {
        code: "dual_hub",
        label: "双 Hub",
        aliases: &["dualhub", "双中心", "双hub"],
    },
    Term {
        code: "dual_homing",
        label: "双归属",
        aliases: &["dualhome", "双归属", "双上行归属"],
    },
    Term {
        code: "ring",
        label: "环网",
        aliases: &["ring_network", "环", "环网", "环形", "环形拓扑"],
    },
    Term {
        code: "chain",
        label: "链式",
        aliases: &["daisy_chain", "链", "链型", "链式", "链式拓扑"],
    },
    Term {
        code: "mesh",
        label: "全网状",
        aliases: &["full_mesh", "网状", "全网状", "全互联", "全连接"],
    },
    Term {
        code: "partial_mesh",
        label: "部分网状",
        aliases: &["partialmesh", "部分网状", "部分互联"],
    },
    Term {
        code: "point_to_point",
        label: "点到点",
        aliases: &["p2p", "pointtopoint", "点到点", "点对点"],
    },
    Term {
        code: "mixed",
        label: "混合拓扑",
        aliases: &["hybrid", "混合", "混合拓扑"],
    },
];

const DEVICE_TYPES: &[Term] = &[
    Term {
        code: "router",
        label: "路由器",
        aliases: &["routers", "路由", "路由器", "路由设备"],
    },
    Term {
        code: "ar",
        label: "接入路由器 (AR)",
        aliases: &[
            "ar_router",
            "access_router",
            "接入路由器",
            "ar路由器",
            "华为ar",
            "huawei_ar",
            "huaweiar",
            "华为ar路由器",
            "华为ar_router",
            "huawei_ar_router",
            "huawei_ar路由器",
            "ar路由",
        ],
    },
    Term {
        code: "s_switch",
        label: "交换机 (S)",
        aliases: &[
            "sswitch",
            "s",
            "s交换机",
            "华为s",
            "huawei_s",
            "huaweis",
            "华为s交换机",
            "华为s_switch",
            "huawei_s_switch",
            "huawei_s交换机",
            "s交换设备",
            "s设备",
        ],
    },
    Term {
        code: "switch",
        label: "交换机",
        aliases: &[
            "switch_device",
            "l2_switch",
            "二层交换机",
            "交换机",
            "交换设备",
            "网络交换机",
        ],
    },
    Term {
        code: "ce_switch",
        label: "CE 数据中心交换机",
        aliases: &[
            "ceswitch",
            "ce",
            "ce交换机",
            "ce数据中心交换机",
            "华为ce",
            "huawei_ce",
            "huaweice",
            "华为ce交换机",
            "华为ceswitch",
            "huawei_ce_switch",
            "huawei_ceswitch",
            "华为ce数据中心交换机",
            "华为ce_switch",
            "huawei_ce数据中心交换机",
            "华为ce_data_center_switch",
            "huawei_ce_data_center_switch",
            "huawei_ce交换机",
            "cloudengine",
            "cloud_engine",
            "华为cloudengine",
            "华为cloud_engine",
            "huawei_cloudengine",
            "huawei_cloud_engine",
            "数据中心交换机",
            "云边缘交换机",
            "云边缘交换设备",
        ],
    },
    Term {
        code: "firewall",
        label: "FW 防火墙",
        aliases: &[
            "fw",
            "fw防火墙",
            "华为fw",
            "huawei_fw",
            "huaweifw",
            "华为fw防火墙",
            "华为fw_firewall",
            "huawei_fw_firewall",
            "huawei_fw防火墙",
            "firewall_device",
            "防火墙",
            "防火墙设备",
        ],
    },
    Term {
        code: "wlan",
        label: "无线系统 (WLAN)",
        aliases: &[
            "wireless_controller_system",
            "wireless_lan",
            "w_lan",
            "华为wlan",
            "huawei_wlan",
            "huaweiwlan",
            "huawei_wireless_lan",
            "华为无线局域网",
            "华为wlan系统",
            "华为无线系统",
            "无线",
            "无线系统",
            "无线局域网",
            "wlan系统",
            "wlan设备",
        ],
    },
    Term {
        code: "ac",
        label: "无线控制器 (AC)",
        aliases: &[
            "access_controller",
            "wireless_ac",
            "wireless_controller_device",
            "wlc",
            "无线控制器",
            "ac控制器",
        ],
    },
    Term {
        code: "ap",
        label: "无线接入点 (AP)",
        aliases: &[
            "access_point",
            "wireless_ap",
            "wireless_access_point",
            "无线接入点",
            "ap接入点",
        ],
    },
    Term {
        code: "server",
        label: "服务器",
        aliases: &["host", "服务器", "主机"],
    },
    Term {
        code: "cloud",
        label: "云",
        aliases: &["云端", "公有云", "私有云", "云资源"],
    },
    Term {
        code: "other",
        label: "其他设备",
        aliases: &["misc", "miscellaneous", "其他", "其他设备", "杂项"],
    },
];

const DOMAINS: &[Term] = &[
    Term {
        code: "core_network",
        label: "核心网",
        aliases: &["core", "corenet", "核心", "核心网", "核心网络"],
    },
    Term {
        code: "access_network",
        label: "接入网",
        aliases: &["access", "accessnet", "接入", "接入网", "接入网络"],
    },
    Term {
        code: "backbone",
        label: "骨干网",
        aliases: &["backbone_network", "骨干", "骨干网", "骨干网络"],
    },
    Term {
        code: "campus",
        label: "园区网",
        aliases: &["campus_network", "园区", "园区网", "园区网络"],
    },
    Term {
        code: "data_center",
        label: "数据中心",
        aliases: &["datacenter", "dc", "数据中心", "数据中心网络"],
    },
    Term {
        code: "wan",
        label: "广域网",
        aliases: &["wide_area_network", "广域", "广域网"],
    },
    Term {
        code: "wireless",
        label: "无线网",
        aliases: &["wlan", "wireless_network", "无线", "无线网", "无线局域网"],
    },
];

const ROLES: &[Term] = &[
    Term {
        code: "super_spine",
        label: "超 Spine",
        aliases: &["superspine", "超脊", "超级spine"],
    },
    Term {
        code: "spine",
        label: "Spine",
        aliases: &["spine_switch", "脊", "脊柱", "spine交换机"],
    },
    Term {
        code: "leaf",
        label: "Leaf",
        aliases: &["leaf_switch", "tor", "叶", "叶交换机"],
    },
    Term {
        code: "border_leaf",
        label: "边界 Leaf",
        aliases: &["borderleaf", "edge_leaf", "边界叶", "边界leaf"],
    },
    Term {
        code: "service_leaf",
        label: "业务 Leaf",
        aliases: &["serviceleaf", "业务叶", "业务leaf"],
    },
    Term {
        code: "vtep",
        label: "VTEP",
        aliases: &["虚拟隧道端点"],
    },
    Term {
        code: "core",
        label: "核心",
        aliases: &[
            "core_switch",
            "core_router",
            "核心",
            "核心层",
            "核心设备",
            "核心交换",
            "核心交换机",
        ],
    },
    Term {
        code: "aggregation",
        label: "汇聚",
        aliases: &[
            "agg",
            "agg_switch",
            "aggregation_router",
            "汇聚",
            "汇聚层",
            "汇聚设备",
            "汇聚交换",
            "汇聚交换机",
        ],
    },
    Term {
        code: "distribution",
        label: "分布",
        aliases: &[
            "dist",
            "distribution_switch",
            "分布",
            "分布层",
            "汇聚分布",
            "分布交换机",
        ],
    },
    Term {
        code: "access",
        label: "接入",
        aliases: &[
            "access_switch",
            "access_layer",
            "access_router",
            "接入",
            "接入层",
            "接入设备",
            "接入交换",
            "接入交换机",
        ],
    },
    Term {
        code: "collapsed_core",
        label: "简化核心",
        aliases: &["folded_core", "核心汇聚", "核心汇聚简化", "简化核心"],
    },
    Term {
        code: "edge",
        label: "边缘",
        aliases: &["edge_device", "边缘", "边缘设备"],
    },
    Term {
        code: "gateway",
        label: "网关",
        aliases: &[
            "gw",
            "gateway_router",
            "网关设备",
            "出口路由",
            "出口路由器",
            "出口网关",
        ],
    },
    Term {
        code: "firewall",
        label: "防火墙",
        aliases: &["fw", "防火墙", "防火墙设备"],
    },
    Term {
        code: "hub",
        label: "中心节点",
        aliases: &["中心", "中心节点", "hub节点", "枢纽"],
    },
    Term {
        code: "spoke",
        label: "分支节点",
        aliases: &["辐射", "分支节点", "站点", "spoke节点"],
    },
    Term {
        code: "branch",
        label: "分支",
        aliases: &["分支机构"],
    },
    Term {
        code: "cpe",
        label: "CPE",
        aliases: &["customer_premises_equipment", "客户前置设备"],
    },
    Term {
        code: "p",
        label: "P",
        aliases: &["provider", "p_router", "骨干p"],
    },
    Term {
        code: "pe",
        label: "PE",
        aliases: &["provider_edge", "pe_router", "provider_edge_router"],
    },
    Term {
        code: "ce",
        label: "CE",
        aliases: &["customer_edge", "ce_router", "customer_edge_router"],
    },
    Term {
        code: "rr",
        label: "RR",
        aliases: &["route_reflector", "routereflector", "路由反射器"],
    },
    Term {
        code: "asbr",
        label: "ASBR",
        aliases: &[
            "autonomous_system_boundary_router",
            "as边界路由器",
            "自治系统边界路由器",
        ],
    },
    Term {
        code: "ac",
        label: "AC",
        aliases: &[
            "wireless_controller",
            "wireless_lan_controller",
            "wlc",
            "无线控制器",
            "ac控制器",
        ],
    },
    Term {
        code: "ap",
        label: "AP",
        aliases: &["access_point", "无线接入点", "ap接入点"],
    },
    Term {
        code: "server",
        label: "服务器",
        aliases: &["host", "服务器"],
    },
];

const LINK_KINDS: &[Term] = &[
    Term {
        code: "peer_link",
        label: "Peer-Link",
        aliases: &["peerlink", "peer", "peer链路"],
    },
    Term {
        code: "keepalive",
        label: "Keepalive",
        aliases: &["keep_alive", "保活"],
    },
    Term {
        code: "heartbeat",
        label: "心跳",
        aliases: &["heart_beat", "心跳线"],
    },
    Term {
        code: "stack",
        label: "堆叠",
        aliases: &["stack_link", "堆叠链路"],
    },
    Term {
        code: "member",
        label: "成员链路",
        aliases: &["member_link", "成员", "成员链路"],
    },
    Term {
        code: "lag",
        label: "LAG",
        aliases: &["link_aggregation", "聚合链路"],
    },
    Term {
        code: "trunk",
        label: "Trunk",
        aliases: &["trunk_link", "干道"],
    },
    Term {
        code: "access",
        label: "Access",
        aliases: &["access_link", "接入链路"],
    },
    Term {
        code: "uplink",
        label: "上联",
        aliases: &["up_link", "上联", "上行链路"],
    },
    Term {
        code: "downlink",
        label: "下联",
        aliases: &["down_link", "下联", "下行链路"],
    },
    Term {
        code: "interconnect",
        label: "互联",
        aliases: &["interconnect_link", "互联", "互联链路"],
    },
    Term {
        code: "routed",
        label: "路由链路",
        aliases: &["routed_link", "路由链路", "三层链路"],
    },
    Term {
        code: "ospf",
        label: "OSPF",
        aliases: &["ospf_link"],
    },
    Term {
        code: "isis",
        label: "IS-IS",
        aliases: &["is_is", "isis_link"],
    },
    Term {
        code: "bgp",
        label: "BGP",
        aliases: &["bgp_link"],
    },
    Term {
        code: "evpn",
        label: "EVPN",
        aliases: &["evpn_link"],
    },
    Term {
        code: "vxlan",
        label: "VXLAN",
        aliases: &["vxlan_tunnel", "vxlan_link"],
    },
    Term {
        code: "vpn",
        label: "VPN",
        aliases: &["vpn_link"],
    },
    Term {
        code: "capwap",
        label: "CAPWAP",
        aliases: &[
            "capwap_tunnel",
            "capwap_link",
            "capwap_control",
            "capwap_data",
            "capwap隧道",
        ],
    },
    Term {
        code: "gre",
        label: "GRE",
        aliases: &["gre_tunnel", "gre_link", "gre隧道"],
    },
    Term {
        code: "mpls_lsp",
        label: "MPLS LSP",
        aliases: &["mpls_lsp_link", "lsp"],
    },
    Term {
        code: "ipsec",
        label: "IPsec",
        aliases: &["ipsec_tunnel", "ipsec隧道"],
    },
    Term {
        code: "tunnel",
        label: "隧道",
        aliases: &["tunnel_link", "隧道链路"],
    },
    Term {
        code: "wireless",
        label: "无线链路",
        aliases: &["wireless_link", "wifi", "wlan"],
    },
    Term {
        code: "primary",
        label: "主链路",
        aliases: &["primary_link", "主", "主用", "主链路"],
    },
    Term {
        code: "backup",
        label: "备链路",
        aliases: &["backup_link", "secondary", "备", "备用", "备份", "备链路"],
    },
    Term {
        code: "ecmp",
        label: "ECMP",
        aliases: &["equal_cost", "等价路由"],
    },
];

const PLANES: &[Term] = &[
    Term {
        code: "underlay",
        label: "Underlay",
        aliases: &["底层", "承载层", "物理承载"],
    },
    Term {
        code: "overlay",
        label: "Overlay",
        aliases: &["叠加", "叠加层", "覆盖层"],
    },
    Term {
        code: "data",
        label: "数据面",
        aliases: &[
            "data_plane",
            "forwarding",
            "forwarding_plane",
            "business",
            "business_plane",
            "业务",
            "业务面",
            "转发",
            "转发面",
        ],
    },
    Term {
        code: "control",
        label: "控制面",
        aliases: &["control_plane", "控制", "控制面", "控制平面"],
    },
    Term {
        code: "management",
        label: "管理面",
        aliases: &["mgmt", "manage", "管理", "管理面", "管理平面"],
    },
];

const PROTECTIONS: &[Term] = &[
    Term {
        code: "primary",
        label: "主用",
        aliases: &["primary_path", "working", "主", "主用", "主链路", "主路径"],
    },
    Term {
        code: "backup",
        label: "备用",
        aliases: &[
            "backup_path",
            "secondary",
            "standby",
            "备",
            "备用",
            "备链路",
            "备路径",
        ],
    },
    Term {
        code: "ecmp",
        label: "ECMP",
        aliases: &["equal_cost", "等价多路径", "等价路由"],
    },
    Term {
        code: "active_standby",
        label: "主备",
        aliases: &[
            "active_standby_path",
            "双机热备",
            "双机主备",
            "主备",
            "主备保护",
        ],
    },
    Term {
        code: "active_active",
        label: "双活",
        aliases: &["dual_active", "双活", "双活保护"],
    },
    Term {
        code: "none",
        label: "无保护",
        aliases: &["unprotected", "无", "无保护"],
    },
];

const PROTOCOLS: &[Term] = &[
    Term {
        code: "ospf",
        label: "OSPF",
        aliases: &[
            "ospf2",
            "ospf_2",
            "ospfv2",
            "ospf3",
            "ospf_3",
            "ospfv3",
            "ospf_link",
        ],
    },
    Term {
        code: "isis",
        label: "IS-IS",
        aliases: &["is_is", "isis_link"],
    },
    Term {
        code: "bgp",
        label: "BGP",
        aliases: &["bgp4", "bgp_4", "bgp_link"],
    },
    Term {
        code: "evpn",
        label: "EVPN",
        aliases: &["evpn_link"],
    },
    Term {
        code: "vxlan",
        label: "VXLAN",
        aliases: &["vxlan_tunnel", "vxlan_link"],
    },
    Term {
        code: "mpls",
        label: "MPLS",
        aliases: &[],
    },
    Term {
        code: "ldp",
        label: "LDP",
        aliases: &[],
    },
    Term {
        code: "rsvp_te",
        label: "RSVP-TE",
        aliases: &[],
    },
    Term {
        code: "vrrp",
        label: "VRRP",
        aliases: &[
            "vrrp2",
            "vrrp_2",
            "vrrpv2",
            "vrrp3",
            "vrrp_3",
            "vrrpv3",
            "vrrp_instance",
        ],
    },
    Term {
        code: "hsrp",
        label: "HSRP",
        aliases: &[
            "hsrp1",
            "hsrpv1",
            "hsrp2",
            "hsrpv2",
            "hot_standby_router_protocol",
        ],
    },
    Term {
        code: "hrp",
        label: "HRP",
        aliases: &["hrp_link"],
    },
    Term {
        code: "mlag",
        label: "MLAG",
        aliases: &["m_lag"],
    },
    Term {
        code: "lacp",
        label: "LACP",
        aliases: &[
            "link_aggregation_control_protocol",
            "802_3ad",
            "ieee_802_3ad",
            "ieee802_3ad",
        ],
    },
    Term {
        code: "bfd",
        label: "BFD",
        aliases: &[],
    },
    Term {
        code: "ipsec",
        label: "IPsec",
        aliases: &[],
    },
    Term {
        code: "capwap",
        label: "CAPWAP",
        aliases: &[
            "capwap_control",
            "capwap_control_channel",
            "capwap_data",
            "capwap_data_channel",
        ],
    },
    Term {
        code: "stp",
        label: "STP",
        aliases: &[
            "spanning_tree",
            "spanning_tree_protocol",
            "802_1d",
            "ieee_802_1d",
            "ieee802_1d",
        ],
    },
    Term {
        code: "rstp",
        label: "RSTP",
        aliases: &[
            "rapid_spanning_tree",
            "rapid_spanning_tree_protocol",
            "802_1w",
            "ieee_802_1w",
            "ieee802_1w",
        ],
    },
    Term {
        code: "mstp",
        label: "MSTP",
        aliases: &[
            "multiple_spanning_tree",
            "multiple_spanning_tree_protocol",
            "802_1s",
            "ieee_802_1s",
            "ieee802_1s",
        ],
    },
    Term {
        code: "vlan",
        label: "VLAN",
        aliases: &[
            "802_1q",
            "ieee_802_1q",
            "ieee802_1q",
            "dot1q",
            "802_1q_vlan",
            "ieee_802_1q_vlan",
        ],
    },
    Term {
        code: "dhcp",
        label: "DHCP",
        aliases: &[
            "dhcp4",
            "dhcpv4",
            "dhcp6",
            "dhcpv6",
            "dynamic_host_configuration_protocol",
        ],
    },
    Term {
        code: "arp",
        label: "ARP",
        aliases: &["address_resolution_protocol"],
    },
    Term {
        code: "gre",
        label: "GRE",
        aliases: &["gre_tunnel", "gre_link", "generic_routing_encapsulation"],
    },
];

const REDUNDANCY_MODES: &[Term] = &[
    Term {
        code: "active_standby",
        label: "主备",
        aliases: &[
            "active_standby_mode",
            "master_backup",
            "master_slave",
            "primary_secondary",
            "双机热备",
            "双机主备",
            "主备冗余",
            "主备",
            "主备模式",
        ],
    },
    Term {
        code: "active_active",
        label: "双活",
        aliases: &[
            "dual_active",
            "active_active_mode",
            "双活",
            "双活模式",
            "双主",
        ],
    },
    Term {
        code: "cluster",
        label: "集群",
        aliases: &["clustering", "集群", "集群模式"],
    },
    Term {
        code: "stack",
        label: "堆叠",
        aliases: &["stacking", "堆叠", "堆叠模式"],
    },
    Term {
        code: "unknown",
        label: "未知",
        aliases: &["unspecified", "未知", "未知模式"],
    },
];

const REDUNDANCY_STATES: &[Term] = &[
    Term {
        code: "active",
        label: "主用",
        aliases: &[
            "master",
            "primary",
            "主",
            "主机",
            "主节点",
            "主用",
            "工作",
            "运行",
        ],
    },
    Term {
        code: "standby",
        label: "备用",
        aliases: &[
            "backup",
            "slave",
            "secondary",
            "备",
            "备机",
            "备节点",
            "从机",
            "备用",
            "待机",
        ],
    },
    Term {
        code: "member",
        label: "成员",
        aliases: &["member_node", "成员", "成员节点"],
    },
    Term {
        code: "unknown",
        label: "未知",
        aliases: &["unspecified", "未知"],
    },
];

const CONTROL_ROLES: &[Term] = &[
    Term {
        code: "primary",
        label: "主控",
        aliases: &["master", "主", "主机", "主控", "主节点"],
    },
    Term {
        code: "secondary",
        label: "备控",
        aliases: &["backup", "slave", "备", "备机", "备控", "从机", "从节点"],
    },
    Term {
        code: "unknown",
        label: "未知",
        aliases: &["unspecified", "未知"],
    },
];

fn lookup(table: &'static [Term], value: &str) -> Option<&'static Term> {
    let key = normalized_key(value);
    table.iter().find(|term| {
        term.code == key.as_ref() || term.aliases.iter().any(|alias| *alias == key.as_ref())
    })
}

fn label(table: &'static [Term], value: &str) -> String {
    lookup(table, value).map_or_else(|| value.trim().to_owned(), |term| term.label.to_owned())
}

fn normalized_key(value: &str) -> Cow<'_, str> {
    let trimmed = value.trim();
    if !trimmed.is_empty()
        && !trimmed.chars().any(char::is_uppercase)
        && trimmed
            .chars()
            .all(|character| character.is_alphanumeric() || character == '_')
    {
        return Cow::Borrowed(trimmed);
    }

    let mut output = String::with_capacity(trimmed.len());
    let mut separator = false;
    let mut previous_was_ascii = false;
    for character in trimmed.chars() {
        if character.is_alphanumeric() {
            let current_is_ascii = character.is_ascii_alphanumeric();
            if separator && !output.is_empty() && previous_was_ascii && current_is_ascii {
                output.push('_');
            }
            separator = false;
            previous_was_ascii = current_is_ascii;
            for lowered in character.to_lowercase() {
                output.push(lowered);
            }
        } else {
            separator = true;
        }
    }
    Cow::Owned(output)
}

fn compound_device_type(value: &str) -> Option<(&'static str, &'static str)> {
    let key = normalized_key(value);
    match key.as_ref() {
        "核心网路由器" | "核心网router" | "core_network_router" => {
            Some(("core_network", "router"))
        }
        "接入网交换机" | "接入网switch" | "access_network_switch" => {
            Some(("access_network", "switch"))
        }
        "接入网路由器" | "接入网router" | "access_network_router" => {
            Some(("access_network", "router"))
        }
        _ => None,
    }
}

pub(super) fn device_type_domain_hint(value: &str) -> Option<&'static str> {
    compound_device_type(value).map(|(domain, _)| domain)
}

/// Returns the stable code for a declared networking solution, when recognized.
#[must_use]
pub fn canonical_solution(value: &str) -> Option<&'static str> {
    lookup(SOLUTIONS, value).map(|term| term.code)
}

/// Returns the stable code for a declared topology, when recognized.
#[must_use]
pub fn canonical_topology(value: &str) -> Option<&'static str> {
    lookup(TOPOLOGIES, value).map(|term| term.code)
}

/// Returns the stable code for a declared device type, when recognized.
#[must_use]
pub fn canonical_device_type(value: &str) -> Option<&'static str> {
    compound_device_type(value)
        .map(|(_, device_type)| device_type)
        .or_else(|| lookup(DEVICE_TYPES, value).map(|term| term.code))
}

/// Returns the stable code for a declared network domain, when recognized.
#[must_use]
pub fn canonical_domain(value: &str) -> Option<&'static str> {
    lookup(DOMAINS, value).map(|term| term.code)
}

/// Returns the stable code for a declared device role, when recognized.
///
/// Device type `CE` resolves through [`canonical_device_type`] to the distinct
/// code `ce_switch`; role `CE` resolves here to `ce`.
#[must_use]
pub fn canonical_role(value: &str) -> Option<&'static str> {
    lookup(ROLES, value).map(|term| term.code)
}

/// Returns the stable code for a declared link kind, when recognized.
#[must_use]
pub fn canonical_link_kind(value: &str) -> Option<&'static str> {
    lookup(LINK_KINDS, value).map(|term| term.code)
}

/// Returns the stable code for a declared network plane, when recognized.
#[must_use]
pub fn canonical_plane(value: &str) -> Option<&'static str> {
    lookup(PLANES, value).map(|term| term.code)
}

/// Returns the stable code for a declared link protection, when recognized.
#[must_use]
pub fn canonical_protection(value: &str) -> Option<&'static str> {
    lookup(PROTECTIONS, value).map(|term| term.code)
}

/// Returns the stable code for a common networking protocol, when recognized.
#[must_use]
pub fn canonical_protocol(value: &str) -> Option<&'static str> {
    lookup(PROTOCOLS, value).map(|term| term.code)
}

/// Returns the stable code for a declared redundancy mode, when recognized.
#[must_use]
pub fn canonical_redundancy_mode(value: &str) -> Option<&'static str> {
    lookup(REDUNDANCY_MODES, value).map(|term| term.code)
}

/// Returns the stable code for a declared redundancy member state, when recognized.
#[must_use]
pub fn canonical_redundancy_state(value: &str) -> Option<&'static str> {
    lookup(REDUNDANCY_STATES, value).map(|term| term.code)
}

/// Returns the stable code for a declared primary/secondary control role.
#[must_use]
pub fn canonical_control_role(value: &str) -> Option<&'static str> {
    lookup(CONTROL_ROLES, value).map(|term| term.code)
}

/// Returns a Chinese display label for a solution, preserving unknown terms.
#[must_use]
pub fn solution_label(value: &str) -> String {
    label(SOLUTIONS, value)
}

/// Returns a Chinese display label for a topology, preserving unknown terms.
#[must_use]
pub fn topology_label(value: &str) -> String {
    label(TOPOLOGIES, value)
}

/// Returns a Chinese display label for a device type, preserving unknown terms.
#[must_use]
pub fn device_type_label(value: &str) -> String {
    let value = compound_device_type(value).map_or(value, |(_, device_type)| device_type);
    label(DEVICE_TYPES, value)
}

/// Returns a Chinese display label for a domain, preserving unknown terms.
#[must_use]
pub fn domain_label(value: &str) -> String {
    label(DOMAINS, value)
}

/// Returns a Chinese display label for a role, preserving unknown terms.
#[must_use]
pub fn role_label(value: &str) -> String {
    label(ROLES, value)
}

/// Returns a Chinese display label for a link kind, preserving unknown terms.
#[must_use]
pub fn link_kind_label(value: &str) -> String {
    label(LINK_KINDS, value)
}

/// Returns a Chinese display label for a network plane, preserving unknown terms.
#[must_use]
pub fn plane_label(value: &str) -> String {
    label(PLANES, value)
}

/// Returns a Chinese display label for link protection, preserving unknown terms.
#[must_use]
pub fn protection_label(value: &str) -> String {
    label(PROTECTIONS, value)
}

/// Returns a display label for a common protocol, preserving unknown terms.
#[must_use]
pub fn protocol_label(value: &str) -> String {
    label(PROTOCOLS, value)
}

/// Returns a Chinese display label for a redundancy mode, preserving unknown terms.
#[must_use]
pub fn redundancy_mode_label(value: &str) -> String {
    label(REDUNDANCY_MODES, value)
}

/// Returns a Chinese display label for a redundancy state, preserving unknown terms.
#[must_use]
pub fn redundancy_state_label(value: &str) -> String {
    label(REDUNDANCY_STATES, value)
}

/// Returns a Chinese display label for a primary/secondary control role.
#[must_use]
pub fn control_role_label(value: &str) -> String {
    label(CONTROL_ROLES, value)
}

pub(super) fn known_role_label(value: &str) -> Option<&'static str> {
    lookup(ROLES, value).map(|term| term.label)
}

/// Broad display category for a declared device type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceCategory {
    Routing,
    Switching,
    Security,
    Wireless,
    Compute,
    Cloud,
    Other,
    Unknown,
}

impl DeviceCategory {
    /// Stable machine-readable category code.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Routing => "routing",
            Self::Switching => "switching",
            Self::Security => "security",
            Self::Wireless => "wireless",
            Self::Compute => "compute",
            Self::Cloud => "cloud",
            Self::Other => "other",
            Self::Unknown => "unknown",
        }
    }

    /// Chinese display label for the category.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Routing => "路由设备",
            Self::Switching => "交换设备",
            Self::Security => "安全设备",
            Self::Wireless => "无线设备",
            Self::Compute => "计算设备",
            Self::Cloud => "云资源",
            Self::Other => "其他设备",
            Self::Unknown => "未知设备",
        }
    }
}

/// Classifies a declared device type without guessing from a node name.
#[must_use]
pub fn device_category(value: &str) -> DeviceCategory {
    match canonical_device_type(value) {
        Some("router" | "ar") => DeviceCategory::Routing,
        Some("s_switch" | "switch" | "ce_switch") => DeviceCategory::Switching,
        Some("firewall") => DeviceCategory::Security,
        Some("wlan" | "ac" | "ap") => DeviceCategory::Wireless,
        Some("server") => DeviceCategory::Compute,
        Some("cloud") => DeviceCategory::Cloud,
        Some("other") => DeviceCategory::Other,
        _ => DeviceCategory::Unknown,
    }
}

/// General top-to-bottom role rank. Smaller values are placed higher.
#[must_use]
pub fn role_rank(value: &str) -> Option<u16> {
    match canonical_role(value)? {
        "super_spine" | "asbr" | "core" | "collapsed_core" | "hub" | "ac" | "p" => Some(0),
        "spine" | "rr" | "pe" | "distribution" | "aggregation" | "spoke" | "branch" | "cpe"
        | "gateway" => Some(1),
        "leaf" | "border_leaf" | "service_leaf" | "vtep" | "ce" | "access" | "edge"
        | "firewall" => Some(2),
        "ap" => Some(3),
        "server" => Some(4),
        _ => None,
    }
}

/// Deterministic role comparison; recognized roles precede unknown roles.
#[must_use]
pub fn compare_roles(left: &str, right: &str) -> Ordering {
    match (role_rank(left), role_rank(right)) {
        (Some(left_rank), Some(right_rank)) => left_rank
            .cmp(&right_rank)
            .then_with(|| left.trim().to_lowercase().cmp(&right.trim().to_lowercase())),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => left.trim().to_lowercase().cmp(&right.trim().to_lowercase()),
    }
}

/// Sorts roles in deterministic top-to-bottom order while preserving every value.
pub fn sort_roles(roles: &mut [String]) {
    roles.sort_by(|left, right| compare_roles(left, right));
}

pub(super) fn solution_role_order(solution: &str, role: &str) -> Option<u64> {
    let solution = canonical_solution(solution)?;
    let role = canonical_role(role)?;
    match solution {
        "sd_wan" => match role {
            "hub" => Some(0),
            "spoke" | "branch" | "cpe" => Some(1),
            _ => None,
        },
        "mpls_l3vpn" | "ip_bearer" | "wan" | "metro" => match role {
            "asbr" => Some(0),
            "p" | "rr" => Some(1),
            "pe" => Some(2),
            "ce" => Some(3),
            _ => None,
        },
        "branch" | "security_edge" => branch_or_security_role_order(role),
        "wlan" => match role {
            "ac" => Some(0),
            "ap" => Some(3),
            _ => None,
        },
        "campus" | "campus_fabric" | "data_center" | "evpn" | "vxlan" | "evpn_vxlan" => {
            role_rank(role).map(u64::from)
        }
        _ => None,
    }
}

pub(super) fn topology_role_order(topology: &str, role: &str) -> Option<u64> {
    let topology = canonical_topology(topology)?;
    let role = canonical_role(role)?;
    let order = u64::from(role_rank(role)?);
    match topology {
        "hierarchical" => Some(order),
        "spine_leaf" | "clos" => matches!(
            role,
            "super_spine" | "spine" | "leaf" | "border_leaf" | "service_leaf" | "vtep" | "server"
        )
        .then_some(order),
        "hub_spoke" | "dual_hub" => {
            matches!(role, "hub" | "spoke" | "branch" | "cpe").then_some(order)
        }
        "collapsed_core" => branch_or_security_role_order(role),
        "dual_homing" => dual_homing_role_order(role),
        _ => None,
    }
}

fn branch_or_security_role_order(role: &str) -> Option<u64> {
    match role {
        "edge" | "gateway" | "hub" | "cpe" => Some(0),
        "branch" | "spoke" => Some(1),
        "firewall" => Some(2),
        "core" | "collapsed_core" => Some(3),
        "distribution" | "aggregation" => Some(4),
        "access" => Some(5),
        "ac" | "ap" | "server" => Some(6),
        _ => None,
    }
}

fn dual_homing_role_order(role: &str) -> Option<u64> {
    match role {
        "p" => Some(0),
        "pe" => Some(1),
        "ce" => Some(2),
        _ => branch_or_security_role_order(role),
    }
}
