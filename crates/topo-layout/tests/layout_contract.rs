use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use topo_core::{validate_bytes, Limits, Point};
use topo_layout::{place, LayoutError, LayoutOptions, LayoutResult, PlacementKind};

fn workspace_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn never_cancel() -> impl Fn() -> bool + Sync {
    || false
}

fn cancel_after(calls: &AtomicUsize, limit: usize) -> impl Fn() -> bool + Sync + '_ {
    move || calls.fetch_add(1, Ordering::SeqCst) >= limit
}

fn validate(json: &str) -> topo_core::ValidatedPackage {
    let cancel = never_cancel();
    validate_bytes(json.as_bytes(), &Limits::default(), &cancel).expect("test package is valid")
}

fn grouped_package(group_sizes: &[usize]) -> topo_core::ValidatedPackage {
    grouped_package_with_options(group_sizes, &[], true)
}

fn grouped_package_with_options(
    group_sizes: &[usize],
    anchors: &[(usize, f64, f64)],
    connect_groups: bool,
) -> topo_core::ValidatedPackage {
    let group_ids: Vec<String> = (0..group_sizes.len())
        .map(|index| format!("g{index:03}"))
        .collect();
    let mut groups = String::new();
    for (index, group_id) in group_ids.iter().enumerate() {
        if index > 0 {
            groups.push(',');
        }
        write!(groups, r#"{{"id":"{group_id}","name":"{group_id}"}}"#).unwrap();
    }

    let mut nodes = String::new();
    let mut ports = String::new();
    let mut links = String::new();
    let mut node_index = 0usize;
    let mut link_index = 0usize;
    let mut previous_node = None;
    for (group_id, &count) in group_ids.iter().zip(group_sizes) {
        let mut previous_group_node = None;
        for local_index in 0..count {
            let node_id = format!("{group_id}n{local_index:03}");
            if node_index > 0 {
                nodes.push(',');
                ports.push(',');
            }
            let position = anchors
                .iter()
                .find(|&&(anchor_index, _, _)| anchor_index == node_index);
            if let Some(&(_, x, y)) = position {
                write!(
                    nodes,
                    r#"{{"id":"{node_id}","name":"{node_id}","tier":"access","layers":["physical"],"group_id":"{group_id}","position":{{"x":{x},"y":{y}}}}}"#
                )
                .unwrap();
            } else {
                write!(
                    nodes,
                    r#"{{"id":"{node_id}","name":"{node_id}","tier":"access","layers":["physical"],"group_id":"{group_id}"}}"#
                )
                .unwrap();
            }
            write!(
                ports,
                r#"{{"id":"{node_id}-p","node_id":"{node_id}","name":"P"}}"#
            )
            .unwrap();
            let linked_from = if local_index > 0 {
                previous_group_node.as_deref()
            } else if connect_groups {
                previous_node.as_deref()
            } else {
                None
            };
            if let Some(previous) = linked_from {
                if link_index > 0 {
                    links.push(',');
                }
                write!(
                    links,
                    r#"{{"id":"l{link_index}","layer":"physical","source_port":"{previous}-p","target_port":"{node_id}-p","direction":"both"}}"#
                )
                .unwrap();
                link_index += 1;
            }
            previous_node = Some(node_id);
            previous_group_node = previous_node.clone();
            node_index += 1;
        }
    }

    let json = format!(
        r#"{{"schema_version":"1.0","network_id":"mixed","name":"Mixed","groups":[{groups}],"nodes":[{nodes}],"ports":[{ports}],"links":[{links}]}}"#
    );
    validate(&json)
}

fn positions_by_id(
    package: &topo_core::ValidatedPackage,
    result: &LayoutResult,
) -> HashMap<String, Point> {
    package
        .snapshot
        .nodes
        .iter()
        .zip(&result.positions)
        .map(|(node, position)| (node.id.clone(), *position))
        .collect()
}

fn bounding_box_aspect(result: &LayoutResult) -> f64 {
    let min_x = result
        .positions
        .iter()
        .map(|point| point.x)
        .fold(f64::INFINITY, f64::min);
    let max_x = result
        .positions
        .iter()
        .map(|point| point.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = result
        .positions
        .iter()
        .map(|point| point.y)
        .fold(f64::INFINITY, f64::min);
    let max_y = result
        .positions
        .iter()
        .map(|point| point.y)
        .fold(f64::NEG_INFINITY, f64::max);
    (max_x - min_x) / (max_y - min_y)
}

fn unique_position_count(result: &LayoutResult) -> usize {
    result
        .positions
        .iter()
        .map(|point| {
            (
                if point.x == 0.0 { 0 } else { point.x.to_bits() },
                if point.y == 0.0 { 0 } else { point.y.to_bits() },
            )
        })
        .collect::<HashSet<_>>()
        .len()
}

fn assert_leading_group_at_top_left(result: &LayoutResult) {
    let leading_group = &result.positions[..100];
    let min_x = leading_group
        .iter()
        .map(|point| point.x)
        .fold(f64::INFINITY, f64::min);
    let max_x = leading_group
        .iter()
        .map(|point| point.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = leading_group
        .iter()
        .map(|point| point.y)
        .fold(f64::INFINITY, f64::min);
    let max_y = leading_group
        .iter()
        .map(|point| point.y)
        .fold(f64::NEG_INFINITY, f64::max);
    assert_eq!(min_x, 0.0);
    assert_eq!(min_y, 0.0);
    assert!(max_x <= 1_080.0);
    assert!(max_y <= 1_800.0);
}

#[test]
fn campus_sample_keeps_anchors_and_places_as07_deterministically() {
    let bytes = fs::read(workspace_path("fixtures/sample/campus.topo.json")).unwrap();
    let cancel = never_cancel();
    let package = validate_bytes(&bytes, &Limits::default(), &cancel).unwrap();
    let options = LayoutOptions::default();

    let first = place(&package.snapshot, &options, &cancel).unwrap();
    let second = place(&package.snapshot, &options, &cancel).unwrap();
    assert_eq!(first.positions, second.positions);
    assert_eq!(first.stats, second.stats);
    assert_eq!(first.placement, second.placement);

    let positions = positions_by_id(&package, &first);
    assert_eq!(positions["pe-01"], Point::new(0.0, 0.0));
    assert_eq!(positions["ag-01"], Point::new(0.0, 180.0));
    assert_eq!(positions["as-07"], Point::new(0.0, 360.0));
    assert_eq!(first.positions.len(), package.snapshot.nodes.len());
    assert_eq!(first.placement[0], PlacementKind::Source);
    assert_eq!(first.placement[1], PlacementKind::Source);
    assert_eq!(first.placement[2], PlacementKind::Automatic);
    assert!(first.collisions.is_empty());
    assert_eq!(first.stats.node_count, 3);
    assert_eq!(first.stats.source_positions, 2);
    assert_eq!(first.stats.missing_positions_before, 1);
    assert_eq!(first.stats.auto_placed, 1);
    assert_eq!(first.stats.components, 1);
    assert_eq!(first.stats.isolated_nodes, 0);
    assert_eq!(first.stats.collision_count, 0);
}

#[test]
fn missing_nodes_are_layered_core_then_aggregation_then_access() {
    let package = validate(
        r#"{
            "schema_version":"1.0","network_id":"layers","name":"Layers",
            "nodes":[
                {"id":"access","name":"Access","tier":"access","layers":["physical"]},
                {"id":"core","name":"Core","tier":"core","layers":["physical"]},
                {"id":"agg","name":"Agg","tier":"aggregation","layers":["physical"]}
            ],
            "ports":[
                {"id":"c1","node_id":"core","name":"C1"},
                {"id":"a1","node_id":"agg","name":"A1"},
                {"id":"a2","node_id":"agg","name":"A2"},
                {"id":"x1","node_id":"access","name":"X1"}
            ],
            "links":[
                {"id":"l1","layer":"physical","source_port":"c1","target_port":"a1","direction":"both"},
                {"id":"l2","layer":"physical","source_port":"a2","target_port":"x1","direction":"both"}
            ]
        }"#,
    );
    let cancel = never_cancel();
    let result = place(&package.snapshot, &LayoutOptions::default(), &cancel).unwrap();
    let positions = positions_by_id(&package, &result);
    assert!(positions["core"].y < positions["agg"].y);
    assert!(positions["agg"].y < positions["access"].y);
    assert_eq!(positions["core"].y, 0.0);
    assert_eq!(positions["agg"].y, 180.0);
    assert_eq!(positions["access"].y, 360.0);
    assert!(result
        .placement
        .iter()
        .all(|kind| *kind == PlacementKind::Automatic));
}

#[test]
fn root_group_blocks_keep_children_visible_and_compact() {
    let package = validate(
        r#"{
            "schema_version":"1.0","network_id":"groups","name":"Groups",
            "groups":[
                {"id":"root","name":"Root"},
                {"id":"child-a","name":"Child A","parent_id":"root"},
                {"id":"child-b","name":"Child B","parent_id":"root"}
            ],
            "nodes":[
                {"id":"n1","name":"N1","tier":"access","layers":["physical"],"group_id":"child-a"},
                {"id":"n2","name":"N2","tier":"access","layers":["physical"],"group_id":"child-a"},
                {"id":"n3","name":"N3","tier":"access","layers":["physical"],"group_id":"child-b"},
                {"id":"n4","name":"N4","tier":"access","layers":["physical"],"group_id":"child-b"}
            ],
            "ports":[
                {"id":"p1","node_id":"n1","name":"P1"},
                {"id":"p2","node_id":"n2","name":"P2"},
                {"id":"p3","node_id":"n3","name":"P3"},
                {"id":"p4","node_id":"n4","name":"P4"}
            ],
            "links":[
                {"id":"l1","layer":"physical","source_port":"p1","target_port":"p2","direction":"both"},
                {"id":"l2","layer":"physical","source_port":"p2","target_port":"p3","direction":"both"},
                {"id":"l3","layer":"physical","source_port":"p3","target_port":"p4","direction":"both"}
            ]
        }"#,
    );
    let cancel = never_cancel();
    let result = place(&package.snapshot, &LayoutOptions::default(), &cancel).unwrap();
    let positions = positions_by_id(&package, &result);
    assert_eq!(positions["n1"].y, positions["n2"].y);
    assert_eq!(positions["n2"].y, positions["n3"].y);
    assert_eq!(positions["n3"].y, positions["n4"].y);
    assert_eq!(positions["n2"].x - positions["n1"].x, 120.0);
    assert!(positions["n3"].x - positions["n2"].x >= 240.0);
    assert_eq!(result.stats.grouped_blocks, 1);
    assert_eq!(result.stats.ungrouped_blocks, 0);
}

#[test]
fn ungrouped_components_and_isolated_nodes_use_separate_stable_regions() {
    let package = validate(
        r#"{
            "schema_version":"1.0","network_id":"components","name":"Components",
            "nodes":[
                {"id":"a1","name":"A1","tier":"access","layers":["physical"]},
                {"id":"a2","name":"A2","tier":"access","layers":["physical"]},
                {"id":"a3","name":"A3","tier":"access","layers":["physical"]},
                {"id":"a4","name":"A4","tier":"access","layers":["physical"]},
                {"id":"b1","name":"B1","tier":"access","layers":["physical"]},
                {"id":"b2","name":"B2","tier":"access","layers":["physical"]},
                {"id":"i1","name":"I1","tier":"access","layers":["physical"]},
                {"id":"i2","name":"I2","tier":"access","layers":["physical"]},
                {"id":"i3","name":"I3","tier":"access","layers":["physical"]}
            ],
            "ports":[
                {"id":"ap1","node_id":"a1","name":"P"},
                {"id":"ap2","node_id":"a2","name":"P"},
                {"id":"ap3","node_id":"a2","name":"P"},
                {"id":"ap4","node_id":"a3","name":"P"},
                {"id":"ap5","node_id":"a3","name":"P"},
                {"id":"ap6","node_id":"a4","name":"P"},
                {"id":"bp1","node_id":"b1","name":"P"},
                {"id":"bp2","node_id":"b2","name":"P"}
            ],
            "links":[
                {"id":"al1","layer":"physical","source_port":"ap1","target_port":"ap2","direction":"both"},
                {"id":"al2","layer":"physical","source_port":"ap3","target_port":"ap4","direction":"both"},
                {"id":"al3","layer":"physical","source_port":"ap5","target_port":"ap6","direction":"both"},
                {"id":"bl1","layer":"physical","source_port":"bp1","target_port":"bp2","direction":"both"}
            ]
        }"#,
    );
    let cancel = never_cancel();
    let result = place(&package.snapshot, &LayoutOptions::default(), &cancel).unwrap();
    let positions = positions_by_id(&package, &result);

    let a_max_x = ["a1", "a2", "a3", "a4"]
        .iter()
        .map(|id| positions[*id].x)
        .fold(f64::NEG_INFINITY, f64::max);
    let b_min_x = ["b1", "b2"]
        .iter()
        .map(|id| positions[*id].x)
        .fold(f64::INFINITY, f64::min);
    assert!(b_min_x > a_max_x);
    assert_eq!(positions["a1"].y, positions["a4"].y);
    assert_eq!(positions["b1"].y, positions["b2"].y);

    let isolated_max_x = ["i1", "i2", "i3"]
        .iter()
        .map(|id| positions[*id].x)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(b_min_x > a_max_x);
    assert!(isolated_max_x >= b_min_x + 360.0);
    assert_eq!(result.stats.components, 5);
    assert_eq!(result.stats.non_isolated_components, 2);
    assert_eq!(result.stats.isolated_nodes, 3);
    assert_eq!(result.stats.isolated_auto_placed, 3);
    assert_eq!(result.stats.ungrouped_blocks, 2);
}

#[test]
fn single_node_loop_is_placed_in_normal_block_not_isolated_region() {
    let package = validate(
        r#"{
            "schema_version":"1.0","network_id":"loop","name":"Loop",
            "nodes":[
                {"id":"loop","name":"Loop","tier":"access","layers":["physical"]}
            ],
            "ports":[
                {"id":"p1","node_id":"loop","name":"P1"},
                {"id":"p2","node_id":"loop","name":"P2"}
            ],
            "links":[
                {"id":"l1","layer":"physical","source_port":"p1","target_port":"p2","direction":"both"}
            ]
        }"#,
    );
    assert_eq!(package.diagnostics.counts_by_code["W_LOOP"], 1);
    assert!(!package
        .diagnostics
        .counts_by_code
        .contains_key("W_ISOLATED"));

    let cancel = never_cancel();
    let result = place(&package.snapshot, &LayoutOptions::default(), &cancel).unwrap();
    assert_eq!(result.positions[0], Point::new(0.0, 0.0));
    assert_eq!(result.stats.components, 1);
    assert_eq!(result.stats.non_isolated_components, 1);
    assert_eq!(result.stats.isolated_nodes, 0);
    assert_eq!(result.stats.isolated_auto_placed, 0);
    assert_eq!(result.stats.ungrouped_blocks, 1);
}

#[test]
fn root_group_components_split_and_blocks_follow_component_size_then_min_id() {
    let package = validate(
        r#"{
            "schema_version":"1.0","network_id":"cross-component","name":"Cross component",
            "groups":[
                {"id":"root","name":"Root"},
                {"id":"child-a","name":"Child A","parent_id":"root"},
                {"id":"child-z","name":"Child Z","parent_id":"root"}
            ],
            "nodes":[
                {"id":"a1","name":"A1","tier":"access","layers":["physical"],"group_id":"child-a"},
                {"id":"a2","name":"A2","tier":"access","layers":["physical"],"group_id":"child-a"},
                {"id":"m1","name":"M1","tier":"access","layers":["physical"]},
                {"id":"m2","name":"M2","tier":"access","layers":["physical"]},
                {"id":"m3","name":"M3","tier":"access","layers":["physical"]},
                {"id":"z1","name":"Z1","tier":"access","layers":["physical"],"group_id":"child-z"},
                {"id":"z2","name":"Z2","tier":"access","layers":["physical"],"group_id":"child-z"},
                {"id":"z3","name":"Z3","tier":"access","layers":["physical"],"group_id":"child-z"},
                {"id":"z4","name":"Z4","tier":"access","layers":["physical"],"group_id":"child-z"}
            ],
            "ports":[
                {"id":"ap1","node_id":"a1","name":"P"},
                {"id":"ap2","node_id":"a2","name":"P"},
                {"id":"mp1","node_id":"m1","name":"P"},
                {"id":"mp2","node_id":"m2","name":"P"},
                {"id":"mp3","node_id":"m3","name":"P"},
                {"id":"zp1","node_id":"z1","name":"P"},
                {"id":"zp2","node_id":"z2","name":"P"},
                {"id":"zp3","node_id":"z3","name":"P"},
                {"id":"zp4","node_id":"z4","name":"P"}
            ],
            "links":[
                {"id":"al1","layer":"physical","source_port":"ap1","target_port":"ap2","direction":"both"},
                {"id":"ml1","layer":"physical","source_port":"mp1","target_port":"mp2","direction":"both"},
                {"id":"ml2","layer":"physical","source_port":"mp2","target_port":"mp3","direction":"both"},
                {"id":"zl1","layer":"physical","source_port":"zp1","target_port":"zp2","direction":"both"},
                {"id":"zl2","layer":"physical","source_port":"zp2","target_port":"zp3","direction":"both"},
                {"id":"zl3","layer":"physical","source_port":"zp3","target_port":"zp4","direction":"both"}
            ]
        }"#,
    );
    let cancel = never_cancel();
    let result = place(&package.snapshot, &LayoutOptions::default(), &cancel).unwrap();
    let positions = positions_by_id(&package, &result);

    assert_eq!(result.stats.grouped_blocks, 2);
    assert_eq!(result.stats.ungrouped_blocks, 1);
    assert_eq!(result.stats.isolated_nodes, 0);

    let z_origin = positions["z1"];
    let m_origin = positions["m1"];
    let a_origin = positions["a1"];
    assert!(z_origin.y < m_origin.y || (z_origin.y == m_origin.y && z_origin.x < m_origin.x));
    assert!(m_origin.y < a_origin.y || (m_origin.y == a_origin.y && m_origin.x < a_origin.x));
    assert!(positions["m1"].x - positions["z4"].x >= 360.0);
    assert_ne!(positions["a1"].y, positions["z1"].y);
}

#[test]
fn row_barycenter_sweeps_align_neighbors_forward_and_backward() {
    let package = validate(
        r#"{
            "schema_version":"1.0","network_id":"barycenter","name":"Barycenter",
            "nodes":[
                {"id":"c1","name":"C1","tier":"core","layers":["physical"]},
                {"id":"c2","name":"C2","tier":"core","layers":["physical"]},
                {"id":"a1","name":"A1","tier":"aggregation","layers":["physical"]},
                {"id":"a2","name":"A2","tier":"aggregation","layers":["physical"]},
                {"id":"b1","name":"B1","tier":"access","layers":["physical"]},
                {"id":"b2","name":"B2","tier":"access","layers":["physical"]}
            ],
            "ports":[
                {"id":"cp1","node_id":"c1","name":"P1"},
                {"id":"cp2","node_id":"c1","name":"P2"},
                {"id":"cq1","node_id":"c2","name":"P1"},
                {"id":"ap1","node_id":"a1","name":"P1"},
                {"id":"ap2","node_id":"a1","name":"P2"},
                {"id":"ap3","node_id":"a1","name":"P3"},
                {"id":"aq1","node_id":"a2","name":"P1"},
                {"id":"bp1","node_id":"b1","name":"P1"},
                {"id":"bp2","node_id":"b1","name":"P2"},
                {"id":"bq1","node_id":"b2","name":"P1"}
            ],
            "links":[
                {"id":"l1","layer":"physical","source_port":"cp1","target_port":"ap1","direction":"both"},
                {"id":"l2","layer":"physical","source_port":"cq1","target_port":"ap2","direction":"both"},
                {"id":"l3","layer":"physical","source_port":"ap3","target_port":"bq1","direction":"both"},
                {"id":"l4","layer":"physical","source_port":"cp2","target_port":"bp1","direction":"both"},
                {"id":"l5","layer":"physical","source_port":"aq1","target_port":"bp2","direction":"both"}
            ]
        }"#,
    );
    let cancel = never_cancel();
    let result = place(&package.snapshot, &LayoutOptions::default(), &cancel).unwrap();
    let positions = positions_by_id(&package, &result);

    assert_eq!(positions["c1"].y, 0.0);
    assert_eq!(positions["a1"].y, 180.0);
    assert_eq!(positions["b1"].y, 360.0);

    // Forward sweep reverses the access row by its aggregation neighbors.
    assert_eq!(positions["b2"].x, 0.0);
    assert_eq!(positions["b1"].x, 120.0);
    // Backward sweep reverses the core row by the already-ordered access row.
    assert_eq!(positions["c2"].x, 0.0);
    assert_eq!(positions["c1"].x, 120.0);
    assert_eq!(positions["a1"].x, 0.0);
    assert_eq!(positions["a2"].x, 120.0);
}

#[test]
fn source_collisions_are_preserved_and_reported_while_missing_nodes_avoid_them() {
    let package = validate(
        r#"{
            "schema_version":"1.0","network_id":"collisions","name":"Collisions",
            "nodes":[
                {"id":"n1","name":"N1","tier":"core","layers":["physical"],"position":{"x":10.5,"y":-2.25}},
                {"id":"n2","name":"N2","tier":"core","layers":["physical"],"position":{"x":10.5,"y":-2.25}},
                {"id":"n3","name":"N3","tier":"access","layers":["physical"]}
            ],
            "ports":[
                {"id":"p1","node_id":"n1","name":"P1"},
                {"id":"p2","node_id":"n2","name":"P2"},
                {"id":"p3","node_id":"n2","name":"P3"},
                {"id":"p4","node_id":"n3","name":"P4"}
            ],
            "links":[
                {"id":"l1","layer":"physical","source_port":"p1","target_port":"p2","direction":"both"},
                {"id":"l2","layer":"physical","source_port":"p3","target_port":"p4","direction":"both"}
            ]
        }"#,
    );
    let cancel = never_cancel();
    let result = place(&package.snapshot, &LayoutOptions::default(), &cancel).unwrap();
    assert_eq!(result.positions[0], Point::new(10.5, -2.25));
    assert_eq!(result.positions[1], Point::new(10.5, -2.25));
    assert_ne!(result.positions[2], Point::new(10.5, -2.25));
    assert_eq!(result.collisions.len(), 1);
    assert_eq!(result.collisions[0].node_indices, vec![0, 1]);
    assert_eq!(result.stats.collision_count, 1);
    assert_eq!(result.stats.colliding_nodes, 2);
    assert_eq!(result.stats.missing_positions_before, 1);
    assert_eq!(result.stats.auto_placed, 1);
}

#[test]
fn placement_ties_follow_stable_ids_not_input_array_order() {
    let forward = validate(
        r#"{
            "schema_version":"1.0","network_id":"stable","name":"Stable",
            "nodes":[
                {"id":"a","name":"A","tier":"access","layers":["physical"]},
                {"id":"b","name":"B","tier":"access","layers":["physical"]},
                {"id":"c","name":"C","tier":"access","layers":["physical"]}
            ],
            "ports":[
                {"id":"pa","node_id":"a","name":"P"},
                {"id":"pb","node_id":"b","name":"P"},
                {"id":"pc","node_id":"c","name":"P"}
            ],
            "links":[
                {"id":"l1","layer":"physical","source_port":"pa","target_port":"pb","direction":"both"},
                {"id":"l2","layer":"physical","source_port":"pb","target_port":"pc","direction":"both"}
            ]
        }"#,
    );
    let reversed = validate(
        r#"{
            "schema_version":"1.0","network_id":"stable","name":"Stable",
            "nodes":[
                {"id":"c","name":"C","tier":"access","layers":["physical"]},
                {"id":"b","name":"B","tier":"access","layers":["physical"]},
                {"id":"a","name":"A","tier":"access","layers":["physical"]}
            ],
            "ports":[
                {"id":"pc","node_id":"c","name":"P"},
                {"id":"pb","node_id":"b","name":"P"},
                {"id":"pa","node_id":"a","name":"P"}
            ],
            "links":[
                {"id":"l2","layer":"physical","source_port":"pb","target_port":"pc","direction":"both"},
                {"id":"l1","layer":"physical","source_port":"pa","target_port":"pb","direction":"both"}
            ]
        }"#,
    );
    let cancel = never_cancel();
    let options = LayoutOptions::default();
    let first = place(&forward.snapshot, &options, &cancel).unwrap();
    let second = place(&reversed.snapshot, &options, &cancel).unwrap();
    assert_eq!(
        positions_by_id(&forward, &first),
        positions_by_id(&reversed, &second)
    );
}

#[test]
fn layout_checks_cancellation_and_rejects_invalid_options() {
    let package = validate(
        r#"{
            "schema_version":"1.0","network_id":"cancel","name":"Cancel",
            "nodes":[],"ports":[],"links":[]
        }"#,
    );
    let always = || true;
    assert_eq!(
        place(&package.snapshot, &LayoutOptions::default(), &always),
        Err(LayoutError::Cancelled)
    );

    let invalid = LayoutOptions {
        horizontal_gap: 0.0,
        ..LayoutOptions::default()
    };
    let never = never_cancel();
    assert!(matches!(
        place(&package.snapshot, &invalid, &never),
        Err(LayoutError::InvalidOptions(_))
    ));

    let calls = AtomicUsize::new(0);
    let cancel_late = || calls.fetch_add(1, Ordering::SeqCst) >= 1;
    assert_eq!(
        place(&package.snapshot, &LayoutOptions::default(), &cancel_late),
        Err(LayoutError::Cancelled)
    );
}

#[test]
fn single_giant_group_cancels_during_block_layout() {
    let package = grouped_package(&[8_192]);
    let calls = AtomicUsize::new(0);
    let cancel = cancel_after(&calls, 45);

    assert_eq!(
        place(&package.snapshot, &LayoutOptions::default(), &cancel),
        Err(LayoutError::Cancelled)
    );
    assert!(calls.load(Ordering::SeqCst) >= 45);
}

#[test]
fn block_clearance_retries_and_position_writes_are_cancellable() {
    let package = grouped_package_with_options(&[4_094, 4_094, 1], &[(8_188, 1_440.0, 0.0)], false);
    let options = LayoutOptions::default();
    let baseline = place(&package.snapshot, &options, &never_cancel()).unwrap();
    assert_eq!(baseline.positions[0], Point::new(0.0, 0.0));
    assert_eq!(baseline.positions[4_094], Point::new(1_560.0, 0.0));
    assert_eq!(baseline.positions[8_188], Point::new(1_440.0, 0.0));
    assert!(baseline.collisions.is_empty());
    assert_eq!(unique_position_count(&baseline), 8_189);

    // These cutoffs isolate the batched write and post-shift clearance scan;
    // the assertions accept any callback total rather than pinning internals.
    let write_calls = AtomicUsize::new(0);
    let cancel_write = cancel_after(&write_calls, 69);
    assert_eq!(
        place(&package.snapshot, &options, &cancel_write),
        Err(LayoutError::Cancelled)
    );

    let retry_calls = AtomicUsize::new(0);
    let cancel_retry = cancel_after(&retry_calls, 70);
    assert_eq!(
        place(&package.snapshot, &options, &cancel_retry),
        Err(LayoutError::Cancelled)
    );
}

#[test]
fn large_block_scans_and_shelf_position_updates_are_cancellable() {
    let package = grouped_package(&[1_400; 4]);
    let options = LayoutOptions {
        max_block_columns: 50,
        ..LayoutOptions::default()
    };
    let baseline = place(&package.snapshot, &options, &never_cancel()).unwrap();
    assert_eq!(baseline.positions[0], Point::new(0.0, 0.0));
    assert_eq!(baseline.positions[1_400], Point::new(6_240.0, 0.0));
    assert_eq!(baseline.positions[2_800], Point::new(6_240.0, 5_220.0));
    assert_eq!(baseline.positions[4_200], Point::new(0.0, 5_220.0));
    assert!(baseline.collisions.is_empty());
    assert_eq!(unique_position_count(&baseline), 5_600);

    // The three cutoffs reach block sizing, the snake scan, and its mirrored
    // position update without pinning the exact number of callbacks.
    let size_calls = AtomicUsize::new(0);
    let cancel_size_scan = cancel_after(&size_calls, 72);
    assert_eq!(
        place(&package.snapshot, &options, &cancel_size_scan),
        Err(LayoutError::Cancelled)
    );

    let scan_calls = AtomicUsize::new(0);
    let cancel_scan = cancel_after(&scan_calls, 88);
    assert_eq!(
        place(&package.snapshot, &options, &cancel_scan),
        Err(LayoutError::Cancelled)
    );

    let update_calls = AtomicUsize::new(0);
    let cancel_update = cancel_after(&update_calls, 89);
    assert_eq!(
        place(&package.snapshot, &options, &cancel_update),
        Err(LayoutError::Cancelled)
    );
}

#[test]
fn mixed_size_groups_with_partial_anchors_stay_deterministic() {
    let anchors = [
        (0usize, -1_800.0, -720.0),
        (2, -1_200.0, -720.0),
        (13, 3_600.0, 720.0),
    ];
    let package = grouped_package_with_options(&[4, 9, 20, 32], &anchors, false);
    let cancel = never_cancel();
    let options = LayoutOptions::default();
    let first = place(&package.snapshot, &options, &cancel).unwrap();
    let second = place(&package.snapshot, &options, &cancel).unwrap();

    assert_eq!(first.positions, second.positions);
    assert_eq!(first.placement, second.placement);
    assert_eq!(first.stats, second.stats);
    for &(index, x, y) in &anchors {
        assert_eq!(first.positions[index], Point::new(x, y));
        assert_eq!(first.placement[index], PlacementKind::Source);
    }
    for (index, kind) in first.placement.iter().enumerate() {
        if !anchors.iter().any(|&(anchor, _, _)| anchor == index) {
            assert_eq!(*kind, PlacementKind::Automatic);
        }
    }
    assert_eq!(first.positions[1], Point::new(-1_680.0, -720.0));
    assert_eq!(first.positions[14], Point::new(3_720.0, 720.0));
    assert!(first.collisions.is_empty());
    assert_eq!(first.stats.source_positions, 3);
    assert_eq!(first.stats.auto_placed, 62);
    assert_eq!(first.stats.components, 4);
    assert_eq!(first.stats.grouped_blocks, 2);
    assert_eq!(first.stats.ungrouped_blocks, 0);
    assert_eq!(unique_position_count(&first), 65);
}

#[test]
fn mixed_size_blocks_balance_geometry_and_snake_shelves() {
    let package = grouped_package(&[3, 6, 15, 30, 60]);
    let cancel = never_cancel();
    let result = place(&package.snapshot, &LayoutOptions::default(), &cancel).unwrap();
    let positions = positions_by_id(&package, &result);

    assert_eq!(result.stats.grouped_blocks, 5);
    assert_eq!(result.stats.ungrouped_blocks, 0);
    assert_eq!(unique_position_count(&result), 114);
    assert_eq!(positions["g000n000"], Point::new(0.0, 0.0));
    assert_eq!(positions["g000n002"], Point::new(240.0, 0.0));
    assert_eq!(positions["g001n000"], Point::new(600.0, 0.0));
    assert_eq!(positions["g002n000"], Point::new(1_440.0, 360.0));
    assert_eq!(positions["g003n000"], Point::new(0.0, 360.0));
    let aspect = bounding_box_aspect(&result);
    assert!(
        (1.15..=1.4).contains(&aspect),
        "mixed block layout aspect {aspect}"
    );
}

#[test]
fn extreme_size_disparity_layouts_without_collisions() {
    let mut group_sizes = vec![1_000];
    group_sizes.extend([3usize; 20]);
    let package = grouped_package(&group_sizes);
    let cancel = never_cancel();
    let result = place(&package.snapshot, &LayoutOptions::default(), &cancel).unwrap();

    assert_eq!(result.stats.grouped_blocks, 21);
    assert_eq!(result.stats.auto_placed, 1_060);
    assert_eq!(unique_position_count(&result), 1_060);
    assert!(result.positions.iter().all(|point| point.is_finite()));
    let positions = positions_by_id(&package, &result);
    assert_eq!(positions["g000n000"], Point::new(0.0, 0.0));
}

#[test]
fn d3_benchmark_layouts_without_auto_collisions() {
    let bytes = fs::read(workspace_path("fixtures/bench/D3.topo.json")).unwrap();
    let cancel = never_cancel();
    let package = validate_bytes(&bytes, &Limits::default(), &cancel).unwrap();
    let options = LayoutOptions::default();
    let first = place(&package.snapshot, &options, &cancel).unwrap();
    let second = place(&package.snapshot, &options, &cancel).unwrap();

    assert_eq!(first.positions.len(), 3_000);
    assert_eq!(first.positions, second.positions);
    assert_eq!(first.stats.auto_placed, 3_000);
    assert_eq!(first.stats.missing_positions_before, 3_000);
    assert_eq!(first.stats.collision_count, 0);
    let aspect = bounding_box_aspect(&first);
    assert!((0.9..=1.55).contains(&aspect), "D3 layout aspect {aspect}");
    assert_eq!(unique_position_count(&first), 3_000);
    assert_leading_group_at_top_left(&first);
}

#[test]
fn d10_benchmark_layouts_with_balanced_aspect_and_no_auto_collisions() {
    let bytes = fs::read(workspace_path("fixtures/bench/D10.topo.json")).unwrap();
    let cancel = never_cancel();
    let package = validate_bytes(&bytes, &Limits::default(), &cancel).unwrap();
    let options = LayoutOptions::default();
    let first = place(&package.snapshot, &options, &cancel).unwrap();
    let second = place(&package.snapshot, &options, &cancel).unwrap();

    assert_eq!(first.positions.len(), 10_000);
    assert_eq!(first.positions, second.positions);
    assert_eq!(first.stats.auto_placed, 10_000);
    assert_eq!(first.stats.missing_positions_before, 10_000);
    assert_eq!(first.stats.collision_count, 0);
    assert_eq!(unique_position_count(&first), 10_000);
    let aspect = bounding_box_aspect(&first);
    assert!((0.9..=1.55).contains(&aspect), "D10 layout aspect {aspect}");
    assert_leading_group_at_top_left(&first);
}
