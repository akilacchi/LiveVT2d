use livevt2d::math::{v2, V2, Xf};
use livevt2d::model::{Mask, Expression, Face, Model, Physics, Role, Side, SourceRef};
use livevt2d::zone::{self, Node};
use livevt2d::rig::{self, Bone, BoneKind, Preset};
use livevt2d::{keys, project, psd, sim};

fn near(a: V2, b: V2) -> bool {
    (a - b).len() < 0.01
}

#[test]
fn unir_y_separar_no_mueve_la_imagen() {
    let mut m = Model::default();
    let neck = m.add("cuello", false);
    let head = m.add("cabeza", false);
    let n = m.get_mut(neck).unwrap();
    n.pos = v2(30.0, -10.0);
    n.rot = 0.7;
    n.scale = 1.5;
    m.get_mut(head).unwrap().pos = v2(5.0, 8.0);
    let before = m.world(head).apply(v2(12.0, 34.0));
    assert!(m.attach(head, Some(neck), None));
    assert!(near(m.world(head).apply(v2(12.0, 34.0)), before));
    assert!(!m.attach(neck, Some(head), None), "no debe permitir ciclos");
    m.remove(neck);
    assert!(near(m.world(head).apply(v2(12.0, 34.0)), before));
}

#[test]
fn el_punto_de_anclaje_gira_sobre_si_mismo() {
    let mut m = Model::default();
    let id = m.add("brazo", false);
    let l = m.get_mut(id).unwrap();
    l.rot = 0.4;
    l.scale = 2.0;
    let before = l.local().apply(v2(3.0, 4.0));
    l.set_pivot(v2(20.0, 5.0));
    assert!(near(l.local().apply(v2(3.0, 4.0)), before));
    let anchor = l.local().apply(l.pivot);
    l.rot = 2.0;
    assert!(near(l.local().apply(l.pivot), anchor));
}

#[test]
fn grupos_orden_y_visibilidad() {
    let mut m = Model::default();
    let back = m.add("fondo", false);
    let g = m.add("cara", true);
    let eye = m.add("ojo", false);
    assert!(m.attach(eye, None, Some(g)));
    assert_eq!(m.tree(), vec![(g, 0), (eye, 1), (back, 0)]);
    m.shift(back, -1);
    assert_eq!(m.tree(), vec![(back, 0), (g, 0), (eye, 1)]);
    m.get_mut(g).unwrap().visible = false;
    assert!(!m.is_visible(eye));
}

#[test]
fn deformacion_en_reposo_no_cambia_nada() {
    let rest = vec![v2(0.0, 0.0), v2(0.0, 50.0), v2(0.0, 100.0)];
    let (o, size) = (v2(0.0, 0.0), v2(40.0, 100.0));
    for p in sim::mesh(o, size, &[], &rest, &rest).iter().zip(sim::mesh(o, size, &[], &[], &[])) {
        assert!(near(*p.0, p.1));
    }
    let mut pose = rest.clone();
    pose[2] = v2(30.0, 90.0);
    assert!(sim::skin(v2(0.0, 100.0), &rest, &pose).x > 20.0);
    assert!(near(sim::skin(v2(0.0, 5.0), &rest, &pose), v2(0.0, 5.0)) || sim::skin(v2(0.0, 5.0), &rest, &pose).len() < 6.0);
    let uv = sim::hit_uv(v2(10.0, 25.0), &sim::mesh(o, size, &[], &[], &[])).unwrap();
    assert!(near(uv, v2(0.25, 0.25)));
}

#[test]
fn las_fisicas_siguen_el_movimiento_y_se_asientan() {
    let chain = vec![v2(0.0, 0.0), v2(0.0, 50.0), v2(0.0, 100.0)];
    let ph = Physics::default();
    let mut rope = sim::Rope::default();
    rope.step(Xf::ID, &chain, &ph);
    let moved = Xf { t: v2(100.0, 0.0), ..Xf::ID };
    let first = rope.step(moved, &chain, &ph);
    assert!(near(first[0], chain[0]), "el anclaje queda fijo");
    assert!(first[2].x < -20.0, "la punta se retrasa");
    let mut last = first;
    for _ in 0..3000 {
        last = rope.step(moved, &chain, &ph);
        assert!(last.iter().all(|p| p.len().is_finite() && p.len() < 250.0));
    }
    assert!((last[2] - chain[2]).len() < 5.0);
}

#[test]
fn guardar_y_abrir() {
    let mut m = Model::default();
    let id = m.add("pelo\tlargo", false);
    let l = m.get_mut(id).unwrap();
    l.images = [Some(0), None];
    l.rest = vec![v2(1.5, 2.0), v2(3.0, 4.25)];
    l.pose = l.rest.clone();
    l.physics = Some(Physics::default());
    let src = vec![SourceRef { path: r"C:\arte\pelo ñ.psd".into(), psd_layer: Some(2) }];
    let text = project::save(&m, &src);
    let (m2, src2) = project::load(&text).unwrap();
    assert_eq!(src2, src);
    assert_eq!(m2.layers[0].name, "pelo largo");
    assert_eq!(m2.layers[0].rest, m.layers[0].rest);
    assert_eq!(m2.layers[0].physics, m.layers[0].physics);
    assert!(project::load("otra cosa").is_err());
}

#[test]
fn lee_psd_con_grupos() {
    let data = include_bytes!("datos/prueba.psd");
    let doc = psd::parse(data).unwrap();
    assert_eq!((doc.w, doc.h), (60, 80));
    let names: Vec<&str> = doc.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Grupo cara", "cabeza", "oculta", "torso"]);
    assert!(doc.layers[0].is_group);
    assert_eq!(doc.layers[1].group, Some(0));
    assert_eq!(doc.layers[3].group, None);
    assert!(!doc.layers[2].visible);
    assert_eq!(&doc.layers[1].rgba[..4], [255, 0, 0, 255]);
    assert_eq!(&doc.layers[3].rgba[..4], [0, 0, 255, 255]);
    assert_eq!((doc.layers[3].left, doc.layers[3].top), (10, 40));
    for cut in (0..data.len()).step_by(7) {
        let _ = psd::parse(&data[..cut]); // un archivo cortado no debe cerrar el programa
    }
}

#[test]
fn agrupar_varias_capas_sin_moverlas() {
    let mut m = Model::default();
    let c = m.add("c", false);
    let b = m.add("b", false);
    let a = m.add("a", false);
    m.get_mut(c).unwrap().pos = v2(7.0, 9.0);
    m.attach(b, Some(c), None);
    let before = [m.world(a).apply(v2(1.0, 1.0)), m.world(b).apply(v2(1.0, 1.0))];
    let g = m.group(&[a, b]).unwrap();
    assert_eq!(m.tree(), vec![(g, 0), (a, 1), (b, 1), (c, 0)]);
    assert!(near(m.world(a).apply(v2(1.0, 1.0)), before[0]));
    assert!(near(m.world(b).apply(v2(1.0, 1.0)), before[1]));
    assert_eq!(m.get(b).unwrap().parent, Some(c), "agrupar no rompe la unión");
    let outer = m.group(&[g, a]).unwrap();
    assert_eq!(m.tree(), vec![(outer, 0), (g, 1), (a, 2), (b, 2), (c, 0)]);
    assert!(m.move_next_to(c, a, false));
    assert_eq!(m.tree(), vec![(outer, 0), (g, 1), (c, 2), (a, 2), (b, 2)]);
    assert!(!m.move_next_to(outer, a, true), "un grupo no puede entrar en sí mismo");
}

#[test]
fn zonas_recortadas_con_la_pluma() {
    let square = [v2(1.0, 1.0), v2(3.0, 1.0), v2(3.0, 3.0), v2(1.0, 3.0)];
    let nodes: Vec<Node> = square.iter().map(|&p| Node { p, h: v2(0.0, 0.0) }).collect();
    let poly = zone::flatten(&nodes, true);
    assert_eq!(poly, square);
    let image = vec![200u8; 4 * 4 * 4];
    let rect = zone::bounds(&poly, 4, 4);
    assert_eq!(rect, [1, 1, 3, 3]);
    assert!(zone::cut(&image, 4, rect, &poly, &[]).iter().all(|&v| v == 200));
    let holed = zone::cut(&image, 4, [0, 0, 4, 4], &[], &[(&poly, false)]);
    assert_eq!(holed.chunks(4).filter(|p| p[3] == 0).count(), 4);
    assert_eq!(holed[(4 + 1) * 4 + 3], 0);
    assert_eq!(holed[3], 200);
    // Un tirador curva el lado.
    let mut curved = nodes.clone();
    curved[0].h = v2(0.0, -2.0);
    assert!(zone::flatten(&curved, true).len() > 4);
    // Contornos fuera de la imagen no deben fallar.
    let out = [v2(-10.0, -10.0), v2(20.0, -5.0), v2(5.0, 30.0)];
    let r = zone::bounds(&out, 4, 4);
    zone::cut(&image, 4, r, &out, &[(&out, true)]);

    let mut m = Model::default();
    let face = m.add("cara", false);
    m.get_mut(face).unwrap().pos = v2(5.0, 6.0);
    m.get_mut(face).unwrap().rot = 0.3;
    let z1 = m.add_zone(face, poly.clone(), v2(2.0, 2.0)).unwrap();
    let z2 = m.add_zone(face, poly.clone(), v2(1.0, 1.0)).unwrap();
    assert!(near(m.world(z1).apply(v2(3.0, 4.0)), m.world(face).apply(v2(3.0, 4.0))));
    assert_eq!(m.holes(face).len(), 2);
    assert_eq!(m.get(z2).unwrap().name, "cara zona 2");
    m.remove(z1);
    assert_eq!(m.holes(face).len(), 1);
}

#[test]
fn fisicas_con_anclaje_propio_y_proyectos_antiguos() {
    let p = Physics::hanging(v2(5.0, 10.0), v2(0.0, 0.0), v2(20.0, 100.0));
    assert_eq!(p.points, vec![(v2(5.0, 10.0), v2(5.0, 100.0))]);
    let mut m = Model::default();
    let id = m.add("pelo", false);
    let l = m.get_mut(id).unwrap();
    l.physics = Some(p.clone());
    l.clip = vec![v2(0.0, 0.0), v2(1.0, 0.0), v2(1.0, 1.0)];
    l.zone_of = Some(9);
    l.cut = true;
    let (m2, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!(m2.layers, m.layers);
    let old = "titere\t1\nlayer\t1\tpelo\t0\t-\t-\t1\t1\t-\t-\t0\t0\t0\t0\t0\t1\t2,3;2,8;2,9\t2,3;2,8;2,9\t0.3,0.1,900,1\n";
    let (m3, _) = project::load(old).unwrap();
    let ph = m3.layers[0].physics.as_ref().unwrap();
    assert_eq!(ph.points, vec![(v2(2.0, 3.0), v2(2.0, 9.0))]);
    assert!(m3.layers[0].rest.is_empty());
}

#[test]
fn nada_se_mueve_en_el_anclaje_ni_detras() {
    let rest = [[v2(0.0, 100.0), v2(0.0, 150.0), v2(0.0, 200.0)]];
    let live = [[v2(0.0, 100.0), v2(30.0, 140.0), v2(60.0, 175.0)]];
    for p in [v2(0.0, 100.0), v2(0.0, 0.0), v2(40.0, 60.0), v2(-80.0, 99.0)] {
        assert!(near(sim::hang(p, &rest, &live), p), "{p:?}");
    }
    assert!(sim::hang(v2(0.0, 200.0), &rest, &live).x > 40.0, "la punta sí se mueve");
}

#[test]
fn cada_punto_del_que_cuelga_queda_fijo() {
    let mut ph = Physics::hanging(v2(0.0, 0.0), v2(0.0, 0.0), v2(100.0, 100.0));
    ph.add_point(v2(100.0, 0.0), v2(0.0, 0.0), v2(100.0, 100.0));
    let rest = ph.ropes();
    let live: Vec<[V2; 3]> = rest.iter().map(|r| [r[0], r[1] + v2(10.0, 0.0), r[2] + v2(20.0, 0.0)]).collect();
    for (a, _) in &ph.points {
        assert!(near(sim::hang(*a, &rest, &live), *a));
    }
    assert!(sim::hang(v2(50.0, 100.0), &rest, &live).x > 60.0);
    let mut m = Model::default();
    let id = m.add("capa", false);
    ph.inertia = 0.7;
    m.get_mut(id).unwrap().physics = Some(ph);
    let (m2, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!(m2.layers, m.layers);
}

#[test]
fn mas_inercia_cuesta_mas_moverlo() {
    let chain = [v2(0.0, 0.0), v2(0.0, 50.0), v2(0.0, 100.0)];
    let swing = |inertia: f32| {
        let ph = Physics { inertia, ..Physics::default() };
        let mut rope = sim::Rope::default();
        let mut most = 0.0f32;
        for i in 0..1200 {
            let x = (i as f32 * sim::DT * 3.0).sin() * 80.0;
            let out = rope.step(Xf { t: v2(x, 0.0), ..Xf::ID }, &chain, &ph);
            assert!(near(out[0], chain[0]));
            most = most.max(out[2].x.abs());
        }
        most
    };
    let (light, mid, heavy) = (swing(0.0), swing(0.5), swing(1.0));
    println!("balanceo: {light} {mid} {heavy}");
    assert!(mid < light * 0.9 && heavy < mid * 0.6);
}

#[test]
fn la_gravedad_deja_colgando_la_cadena() {
    // Dibujada en horizontal: con gravedad debe caer bajo el anclaje.
    let drawn = [v2(0.0, 0.0), v2(100.0, 0.0), v2(200.0, 0.0)];
    let ph = Physics::default();
    let mut rope = sim::Rope::default();
    let mut out = Vec::new();
    for _ in 0..2400 {
        out = rope.step(Xf::ID, &drawn, &ph);
    }
    assert!(out[2].y > 195.0 && out[2].x.abs() < 15.0, "{out:?}");
}

#[test]
fn partes_del_cuerpo_y_fotogramas() {
    let mut m = Model::default();
    let pupil = m.add("pupila", false);
    let closed = m.add("cerrado", false);
    let half = m.add("medio", false);
    let eye = m.add("ojo", false);
    let right = m.add("ojo derecho", false);
    let right_closed = m.add("cerrado derecho", false);
    m.get_mut(right).unwrap().pos = v2(300.0, 0.0);
    let mouth = m.add("boca", false);
    let open = m.add("boca abierta", false);
    m.assign_role(eye, Role::EyeOpen, Side::Left);
    m.assign_role(right, Role::EyeOpen, Side::Right);
    m.assign_role(closed, Role::EyeClosed, Side::Left);
    m.assign_role(right_closed, Role::EyeClosed, Side::Right);
    m.assign_role(pupil, Role::Pupil, Side::Left);
    m.assign_role(half, Role::EyeHalf1, Side::Left);
    m.assign_role(mouth, Role::MouthClosed, Side::Left);
    m.assign_role(open, Role::MouthOpen, Side::Both);
    let group = |id| m.get(id).unwrap().group;
    assert!(group(pupil).is_some() && group(pupil) == group(eye));
    assert!(group(closed) == group(eye) && group(half) == group(eye));
    assert_eq!(group(right), group(right_closed));
    assert_ne!(group(right), group(eye));
    assert_eq!(group(mouth), group(open));
    assert_eq!(m.mask_of(pupil), vec![eye]);
    assert!(m.index(pupil) < m.index(eye) && m.index(pupil) < m.index(half), "la pupila va delante");

    let shown = |face: Face| [eye, half, closed, right, right_closed, pupil].map(|id| m.is_shown(id, face));
    assert_eq!(shown(Face::default()), [true, false, false, true, false, true]);
    // Guiño izquierdo: a medias y del todo, sin tocar el derecho.
    assert_eq!(shown(Face { left: 0.5, ..Face::default() }), [false, true, false, true, false, true]);
    assert_eq!(shown(Face { left: 1.0, ..Face::default() }), [false, false, true, true, false, false]);
    assert_eq!(m.closure_of(Side::Left, Role::EyeHalf1), 0.5);
    assert!(!m.is_shown(open, Face::default()));
    assert!(m.is_shown(open, Face { mouth_open: true, ..Face::default() }));
    let (m2, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!(m2.layers, m.layers);
}

#[test]
fn el_pecho_respira_sin_recortar() {
    let mut m = Model::default();
    let torso = m.add("torso", false);
    let zone = m.add_zone(torso, vec![v2(0.0, 0.0), v2(10.0, 0.0), v2(10.0, 10.0)], v2(5.0, 5.0)).unwrap();
    m.assign_role(zone, Role::Chest, Side::Both);
    assert!(m.holes(torso).is_empty());
    assert_eq!(m.chests(torso).len(), 1);
    assert!(!m.is_shown(zone, Face::default()));
    let (c, r) = (v2(50.0, 50.0), v2(20.0, 20.0));
    assert!(sim::bulge(v2(60.0, 50.0), c, r, 0.1).x > 60.3);
    assert!(near(sim::bulge(c, c, r, 0.1), c));
    assert!(near(sim::bulge(v2(80.0, 50.0), c, r, 0.1), v2(80.0, 50.0)));
}

#[test]
fn viento_sin_gravedad_no_hace_caer() {
    let drawn = [v2(0.0, 0.0), v2(100.0, 0.0), v2(200.0, 0.0)];
    let calm = Physics { gravity: 0.0, stiffness: 0.18, damping: 0.4, ..Physics::default() };
    let run = |ph: &Physics| {
        let mut rope = sim::Rope::default();
        let mut most = v2(0.0, 0.0);
        for _ in 0..1200 {
            let out = rope.step(Xf::ID, &drawn, ph);
            let d = out[2] - drawn[2];
            most = v2(most.x.max(d.x.abs()), most.y.max(d.y.abs()));
        }
        most
    };
    assert!(run(&calm).len() < 1.0, "sin viento ni movimiento se queda como se dibujó");
    // Cuerda vertical para que el viento horizontal la empuje.
    let vertical = [v2(0.0, 0.0), v2(0.0, 100.0), v2(0.0, 200.0)];
    let mut rope = sim::Rope::default();
    let windy = Physics { wind: 50.0, ..calm };
    let mut most = 0.0f32;
    for _ in 0..1200 {
        most = most.max(rope.step(Xf::ID, &vertical, &windy)[2].x);
    }
    assert!(most > 5.0 && most < 200.0, "{most}");
}

#[test]
fn color_del_ojo_y_recorrido_de_pupila() {
    let mut px = vec![250u8; 100 * 4];
    for p in px.chunks_mut(4).take(30) {
        p.copy_from_slice(&[200, 150, 120, 255]); // párpado
    }
    for p in px.chunks_mut(4).skip(30) {
        p[3] = 255;
    }
    let white = zone::common_color(&px);
    assert_eq!(white, [250, 250, 250]);
    assert!(!zone::similar(&px[..4], white));
    let r = zone::pupil_range(v2(100.0, 60.0), v2(40.0, 40.0));
    assert!(r.x > 40.0 && r.y > 15.0, "{r:?}");
}

#[test]
fn hueco_rellenado_y_mascara() {
    let mut image = vec![255u8; 10 * 10 * 4];
    for y in 3..7 {
        for x in 3..7 {
            image[(y * 10 + x) * 4..(y * 10 + x) * 4 + 3].fill(0); // pupila negra
        }
    }
    let hole = [v2(3.0, 3.0), v2(7.0, 3.0), v2(7.0, 7.0), v2(3.0, 7.0)];
    let filled = zone::cut(&image, 10, [0, 0, 10, 10], &[], &[(&hole, true)]);
    assert!(filled.iter().all(|&v| v == 255), "el blanco del ojo tapa el hueco");

    let mut pupil = vec![255u8; 4 * 4 * 4];
    zone::mask(&mut pupil, [3, 3, 7, 7], |p| if p.x < 5.0 { 255 } else { 0 });
    assert_eq!(pupil.chunks(4).filter(|p| p[3] == 0).count(), 8);
    let mut dot = vec![0u8; 10 * 10 * 4];
    dot[(2 * 10 + 5) * 4 + 3] = 255;
    assert_eq!(zone::opaque_bounds(&dot, 10, 10), [5, 2, 6, 3]);
}

#[test]
fn reflejar_y_volver_a_unir() {
    let mut m = Model::default();
    let base = m.add("base", false);
    let eye = m.add("ojo", false);
    let b = m.get_mut(base).unwrap();
    b.rot = 0.4;
    b.scale = 2.0;
    b.flip_x = true;
    let e = m.get_mut(eye).unwrap();
    e.pivot = v2(10.0, 5.0);
    e.rot = 0.3;
    e.flip_y = true;
    let probe = [v2(0.0, 0.0), v2(7.0, 3.0), v2(-2.0, 9.0)];
    let before = probe.map(|p| m.world(eye).apply(p));
    assert!(m.attach(eye, Some(base), None));
    for (p, q) in probe.into_iter().zip(before) {
        assert!(near(m.world(eye).apply(p), q));
        assert!(near(m.world(eye).inverse(q), p));
    }
    let l = m.get_mut(eye).unwrap();
    let anchor = l.local().apply(l.pivot);
    l.set_flip(true, false);
    assert!(near(l.local().apply(l.pivot), anchor), "reflejar no desplaza el anclaje");
    l.set_pivot(v2(0.0, 0.0));
}

#[test]
fn duplicar_en_espejo_un_ojo_completo() {
    let mut m = Model::default();
    let pupil = m.add("pupila", false);
    let eye = m.add("ojo", false);
    m.get_mut(eye).unwrap().pos = v2(-100.0, 0.0);
    m.get_mut(pupil).unwrap().pos = v2(-90.0, 0.0);
    m.assign_role(eye, Role::EyeOpen, Side::Left);
    m.assign_role(pupil, Role::Pupil, Side::Left);
    let group = m.get(eye).unwrap().group.unwrap();
    let copies = m.duplicate(&[group], true);
    assert_eq!((copies.len(), m.layers.len()), (1, 6));
    let right: Vec<u32> = m.layers.iter().filter(|l| l.side == Side::Right).map(|l| l.id).collect();
    assert_eq!(right.len(), 2);
    assert_eq!(m.get(copies[0]).unwrap().name, "Ojo derecho");
    let new_eye = *right.iter().find(|&&id| m.get(id).unwrap().role == Role::EyeOpen).unwrap();
    let new_pupil = *right.iter().find(|&&id| m.get(id).unwrap().role == Role::Pupil).unwrap();
    assert_eq!(m.mask_of(new_pupil), vec![new_eye]);
    let p = v2(4.0, 6.0);
    let (a, b) = (m.world(eye).apply(p), m.world(new_eye).apply(p));
    assert!(near(b, v2(-a.x, a.y)), "{a:?} {b:?}");
    let plain = m.duplicate(&[eye], false);
    assert_eq!(m.get(plain[0]).unwrap().group, Some(group));
    assert!(near(m.world(plain[0]).apply(p), a + v2(20.0, 20.0)));
}

#[test]
fn deformar_una_ceja() {
    let mut offsets = vec![v2(0.0, 0.0); zone::WARP_COLS * zone::WARP_ROWS];
    assert_eq!(zone::warp(&offsets, v2(0.3, 0.7)), v2(0.0, 0.0));
    for n in 0..offsets.len() {
        let f = zone::warp_point(n);
        offsets[n] = v2(0.0, if n % zone::WARP_COLS == 2 { -10.0 } else { 0.0 });
        assert!(f.x <= 1.0 && f.y <= 1.0);
    }
    for n in 0..offsets.len() {
        assert!(near(zone::warp(&offsets, zone::warp_point(n)), offsets[n]), "pasa por cada punto");
    }
    let between = zone::warp(&offsets, v2(0.375, 0.5)).y;
    assert!(between < -2.0 && between > -9.0, "curva suave: {between}");
}

#[test]
fn expresiones_se_combinan_y_se_guardan() {
    let mut m = Model::default();
    let brow = m.add("ceja", false);
    let tear = m.add("lágrima", false);
    m.get_mut(tear).unwrap().visible = false;
    m.expressions.push(Expression { name: "miedo".into(), key: b'1', mods: keys::CTRL, poses: Vec::new(), variants: Vec::new() });
    let p = m.expressions[0].pose_mut(brow);
    p.pos = v2(0.0, -20.0);
    p.warp = vec![v2(1.0, 2.0); 15];
    m.expressions[0].pose_mut(tear).visible = Some(true);
    let half = [(0, 0.5)];
    assert!(near(m.posed_world(brow, &half).apply(v2(0.0, 0.0)), v2(0.0, -10.0)));
    assert!(near(m.world(brow).apply(v2(0.0, 0.0)), v2(0.0, 0.0)), "la base no cambia");
    assert_eq!(m.warp_of(brow, &half)[7], v2(0.5, 1.0));
    assert!(!m.is_shown(tear, Face::default()));
    assert!(m.shown_in(tear, Face::default(), &[(0, 1.0)]));
    let (m2, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!(m2.expressions, m.expressions);
    assert_eq!(m2.layers, m.layers);
    let copy = m.duplicate(&[brow], false)[0];
    assert_eq!(m.expressions[0].pose(copy), m.expressions[0].pose(brow));
    m.remove(brow);
    assert!(m.expressions[0].pose(brow).is_none());
}

#[test]
fn borrar_un_archivo_importado() {
    let mut m = Model::default();
    let a = m.add("a", false);
    let b = m.add("b", false);
    m.get_mut(a).unwrap().images = [Some(0), None];
    m.get_mut(b).unwrap().images = [Some(1), Some(0)];
    assert_eq!(m.uses_image(0), 2);
    m.remove_image(0);
    assert!(m.get(a).is_none());
    assert_eq!(m.get(b).unwrap().images, [Some(1), None]);
}

#[test]
fn nombres_de_teclas() {
    for name in ["A", "7", "F1", "F12"] {
        assert_eq!(keys::name(keys::code(name).unwrap()), name);
    }
    assert!(keys::code("Space").is_none() && keys::code("F13").is_none());
    assert_eq!(keys::label(b'1', keys::CTRL | keys::ALT), "Ctrl+Alt+1");
    assert!(keys::reserved(b'Q', 0) && !keys::reserved(b'Q', keys::CTRL));
}

#[test]
fn la_pupila_no_sale_de_su_zona() {
    // Ojo de 340x160 y pupila de 150x150, como en la prueba del usuario.
    let safe = zone::default_safe(v2(0.0, 0.0), v2(340.0, 160.0), v2(150.0, 150.0));
    assert_eq!(safe.1, v2(95.0, 16.0));
    assert!(near(zone::safe_look(v2(9.0, 0.0), 1.0, safe), v2(95.0, 0.0)));
    let turned = (safe.0, safe.1, std::f32::consts::FRAC_PI_2);
    assert!(near(zone::safe_look(v2(0.0, 1.0), 1.0, turned), v2(0.0, 95.0)), "la elipse gira");
    assert!(near(zone::safe_look(v2(0.0, -1.0), 0.5, safe), v2(0.0, -8.0)));
    assert_eq!(zone::safe_look(v2(0.0, 0.0), 1.0, safe), v2(0.0, 0.0));
}

#[test]
fn formas_de_boca() {
    let mut m = Model::default();
    let line = m.add("boca", false);
    let open = m.add("abierta", false);
    m.assign_role(line, Role::MouthClosed, Side::Both);
    m.assign_role(open, Role::MouthOpen, Side::Both);
    m.get_mut(line).unwrap().shape_mut(1).warp = vec![v2(1.0, 1.0); 15];
    let e = Face { shape: Some(1), ..Face::default() };
    assert!(m.is_shown(line, e) && !m.is_shown(open, e), "la forma E sustituye al cuadro abierto");
    let a = Face { mouth_open: true, ..Face::default() };
    assert!(m.is_shown(open, a) && !m.is_shown(line, a), "sin forma A se usa el dibujo abierto");
    assert!(m.is_shown(line, Face::default()) && !m.is_shown(open, Face::default()));
    assert_eq!(m.warp_with(line, &[], Some(1))[0], v2(1.0, 1.0));
    assert!(m.warp_with(line, &[], None).is_empty());
    m.get_mut(open).unwrap().shape_mut(3);
    m.prune_shapes(Some((open, 3)));
    assert!(m.get(open).unwrap().shape(3).is_some(), "la que se edita se conserva");
    m.prune_shapes(None);
    assert!(m.get(open).unwrap().shape(3).is_none() && m.get(line).unwrap().shape(1).is_some());
    assert_eq!(Face::default().openness(), 0.0);
    assert_eq!(a.openness(), 1.0);
}

#[test]
fn mandibula_mascaras_y_guardado() {
    assert_eq!(zone::jaw_weight(10.0, 60.0, 100.0), 0.0);
    assert_eq!(zone::jaw_weight(95.0, 60.0, 100.0), 1.0);
    let mut m = Model::default();
    let teeth = m.add("dientes", false);
    let tongue = m.add("lengua", false);
    let hole = m.add("hueco", false);
    m.get_mut(teeth).unwrap().jaw_follow = true;
    m.get_mut(tongue).unwrap().parent = Some(teeth);
    assert!(m.follows_jaw(tongue) && !m.follows_jaw(hole));
    let l = m.get_mut(tongue).unwrap();
    l.mask = Some(Mask::Layer(hole));
    l.mask_invert = true;
    l.safe = Some((v2(1.0, 2.0), v2(3.0, 4.0), 0.5));
    l.jaw_area = vec![v2(1.0, 1.0), v2(2.0, 3.0)];
    l.shape_mut(3).image = Some(2);
    m.get_mut(teeth).unwrap().mask = Some(Mask::Draw(vec![vec![v2(0.0, 0.0), v2(5.0, 0.0), v2(5.0, 5.0)]]));
    m.get_mut(hole).unwrap().mask = Some(Mask::File(1));
    assert_eq!((m.uses_image(1), m.uses_image(2)), (1, 1));
    let (loaded, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!(loaded.layers, m.layers);
    let copies = m.duplicate(&[tongue, hole], false);
    let new_tongue = copies.iter().map(|&c| m.get(c).unwrap()).find(|l| l.name.starts_with("lengua")).unwrap();
    assert!(matches!(new_tongue.mask, Some(Mask::Layer(x)) if x != hole));
    m.remove_image(1);
    assert!(m.get(hole).unwrap().mask.is_none());
    m.remove(hole);
    assert!(m.get(tongue).unwrap().mask.is_none());
}

#[test]
fn giro_y_su_espejo() {
    let mut m = Model::default();
    let nose = m.add("nariz", false);
    let left = m.add("ceja i", false);
    let right = m.add("ceja d", false);
    m.assign_role(nose, Role::Nose, Side::Both);
    m.assign_role(left, Role::Brow, Side::Left);
    m.assign_role(right, Role::Brow, Side::Right);
    assert!(near(m.turn_pose(nose, 100.0).pos, v2(10.0, 0.0)), "giro automático");
    m.turn.pose_mut(left).pos = v2(12.0, 1.0);
    m.turn.pose_mut(right).pos = v2(3.0, 0.0);
    let d = m.turn_expression(100.0, false);
    assert!(near(d.pose(left).unwrap().pos, v2(12.0, 1.0)));
    let a = m.turn_expression(100.0, true);
    assert!(near(a.pose(nose).unwrap().pos, v2(-10.0, 0.0)));
    assert!(near(a.pose(left).unwrap().pos, v2(-3.0, 0.0)), "toma la del otro lado");
    assert!(near(a.pose(right).unwrap().pos, v2(-12.0, 1.0)));
    m.live.0 = a;
    assert!(near(m.posed_world(nose, &[(rig::LIVE, 0.5)]).apply(v2(0.0, 0.0)), v2(-5.0, 0.0)));
    let mut warp = vec![v2(0.0, 0.0); 15];
    warp[0] = v2(2.0, 3.0);
    let pose = livevt2d::model::Pose { warp, ..Default::default() };
    assert_eq!(rig::mirror_pose(&pose).warp[4], v2(-2.0, 3.0));
}

#[test]
fn partes_nuevas_no_se_ocultan() {
    let mut m = Model::default();
    let tongue = m.add("lengua", false);
    m.assign_role(tongue, Role::Tongue, Side::Left);
    assert_eq!(m.get(tongue).unwrap().side, Side::Both);
    assert!(m.get(tongue).unwrap().jaw_follow && m.is_shown(tongue, Face::default()));
    assert!(!keys::reserved(b'A', keys::CTRL) && keys::reserved(b'A', 0) && keys::reserved(b'D', 0));
}

#[test]
fn mandibula_marcada_con_la_pluma() {
    let poly = [v2(0.0, 50.0), v2(100.0, 50.0), v2(100.0, 100.0), v2(0.0, 100.0)];
    assert_eq!(zone::jaw_area_weight(&poly, v2(50.0, 50.5), 5.0).round(), 0.0, "arriba quieta");
    assert_eq!(zone::jaw_area_weight(&poly, v2(50.0, 90.0), 5.0), 1.0);
    assert_eq!(zone::jaw_area_weight(&poly, v2(50.0, 20.0), 5.0), 0.0);
    let edge = zone::jaw_area_weight(&poly, v2(102.0, 90.0), 5.0);
    assert!(edge > 0.0 && edge < 1.0, "se desvanece: {edge}");
}

#[test]
fn deformaciones_predefinidas_y_huesos() {
    let size = v2(100.0, 20.0);
    let angry = Preset::BrowAngry.warp(Side::Left, size, 1.0);
    assert!(angry[4].y > 0.0 && angry[0].y < 0.0, "ceja izquierda: baja el extremo interior");
    let mirrored = Preset::BrowAngry.warp(Side::Right, size, 1.0);
    assert!(mirrored[0].y > 0.0 && mirrored[4].y < 0.0);
    let smile = Preset::Smile.warp(Side::Both, size, 1.0);
    assert!(smile[5].y < smile[7].y, "las comisuras suben");

    let mut m = Model::default();
    let brow = m.add("ceja", false);
    let mouth = m.add("boca", false);
    let face = m.add("cara", false);
    m.assign_role(brow, Role::Brow, Side::Left);
    m.assign_role(mouth, Role::MouthClosed, Side::Both);
    m.assign_role(face, Role::Face, Side::Both);
    assert_eq!(m.add_preset_expressions(&[(brow, size), (mouth, size)], &[]), 5);
    assert_eq!(m.add_preset_expressions(&[(brow, size), (mouth, size)], &[]), 0, "no se repiten");
    m.bones = m.auto_bones(&[(face, v2(-50.0, -50.0), v2(50.0, 50.0)), (brow, v2(-30.0, -20.0), v2(-10.0, -15.0))]);
    let kinds: Vec<BoneKind> = m.bones.iter().map(|b| b.kind).collect();
    assert_eq!(kinds, [BoneKind::Head, BoneKind::Brow, BoneKind::Jaw]);
    assert!(m.bone_moves(&m.bones[1], brow) && !m.bone_moves(&m.bones[1], face));
    let head: &Bone = &m.bones[0];
    assert!(near(head.apply(1.0, head.joint), head.joint));
    assert!(head.apply(1.0, head.tip).x > head.tip.x);
    m.turn.pose_mut(brow).rot = 0.2;
    let (loaded, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!(loaded, m);
}

#[test]
fn rastreo_openseeface() {
    use livevt2d::tracking::{self, Calibration};
    let rest = tracking::parse_openseeface(include_bytes!("datos/osf_reposo.bin")).unwrap();
    let talk = tracking::parse_openseeface(include_bytes!("datos/osf_habla.bin")).expect("usa la cara detectada");
    assert!(tracking::parse_openseeface(&[0; 100]).is_none());
    assert!((rest.mouth_wide - 0.8).abs() < 1e-3 && rest.roll.abs() < 1e-3 && rest.yaw.abs() < 1e-3, "{rest:?}");
    assert!((rest.brow_r - 0.35).abs() < 1e-3 && (rest.gaze.x - 0.4).abs() < 1e-3);
    assert_eq!((rest.eye_r, rest.eye_l), (1.0, 0.9));
    let mut cal = Calibration::default();
    for _ in 0..tracking::CALIBRATION_FRAMES {
        cal.add(rest);
    }
    let neutral = cal.neutral.expect("calibrado");
    let still = tracking::controls(&rest, &neutral, true);
    assert_eq!((still.turn, still.mouth, still.shape, still.eyes), (0.0, 0.0, None, [0.0, 0.0]));
    let c = tracking::controls(&talk, &neutral, false);
    assert!(c.turn > 0.4 && c.mouth > 0.9 && c.shape == Some(0), "{c:?}");
    assert!(tracking::controls(&talk, &neutral, true).turn < -0.4, "en espejo gira al otro lado");
    let mut wink = rest;
    wink.eye_r = 0.0;
    assert_eq!(tracking::controls(&wink, &neutral, true).eyes, [0.0, 1.0], "tu ojo derecho queda a la derecha");
    assert_eq!(tracking::controls(&wink, &neutral, false).eyes, [1.0, 0.0]);
}

#[test]
fn rastreo_del_ayudante_y_vocales() {
    use livevt2d::tracking;
    let s = tracking::parse_helper(b"LVT1 0.1 0 0 1 1 0 0 0.4 0.55 0 0.33 0.33").unwrap();
    assert_eq!((s.yaw, s.mouth_wide), (0.1, 0.55));
    assert!(tracking::parse_helper(b"LVT1 1 2").is_none() && tracking::parse_helper(b"hola").is_none());
    assert_eq!(tracking::vowel(0.05, 0.0), None);
    assert_eq!(tracking::vowel(0.8, -1.0), Some(3));
    assert_eq!(tracking::vowel(0.3, -1.0), Some(4));
    assert_eq!(tracking::vowel(0.2, 1.0), Some(2));
    let a = tracking::Controls::default();
    let b = tracking::Controls { turn: 1.0, ..a };
    let mid = tracking::smooth(a, b, 0.016, 0.08).turn;
    assert!(mid > 0.1 && mid < 0.3);
}

#[test]
fn espejo_y_pareja_de_cejas() {
    use livevt2d::{model::*, zone};
    let mut warp = vec![v2(0.0, 0.0); zone::WARP_COLS * zone::WARP_ROWS];
    warp[0] = v2(3.0, 5.0);
    let flipped = zone::mirror_warp(&warp, true);
    assert_eq!(flipped[zone::WARP_COLS - 1], v2(-3.0, 5.0));
    assert_eq!(zone::mirror_warp(&warp, false)[zone::WARP_COLS * 2], v2(3.0, -5.0));
    assert_eq!(zone::mirror_warp(&flipped, true), warp);

    // Dos capas «EB» sin lado marcado: se deduce de dónde están.
    let mut m = Model::default();
    let left = m.add("EB", false);
    let right = m.add("EB", false);
    let face = m.add("cara", false);
    m.assign_role(face, Role::Face, Side::Both);
    for id in [left, right] {
        m.assign_role(id, Role::Brow, Side::Both);
    }
    let rects = [
        (face, v2(-100.0, -100.0), v2(100.0, 100.0)),
        (left, v2(-60.0, -40.0), v2(-20.0, -30.0)),
        (right, v2(20.0, -40.0), v2(60.0, -30.0)),
    ];
    assert_eq!(m.screen_side(left, &rects), Side::Left);
    assert_eq!(m.screen_side(right, &rects), Side::Right);
    assert_eq!(m.pair_of(left, &rects), Some(right));
    assert_eq!(m.pair_of(face, &rects), None);
    let size = v2(40.0, 10.0);
    m.add_preset_expressions(&[(left, size), (right, size)], &rects);
    let angry = m.expressions.iter().find(|e| e.name == "Enojo").unwrap();
    let (a, b) = (angry.pose(left).unwrap().warp.clone(), angry.pose(right).unwrap().warp.clone());
    let mirrored = zone::mirror_warp(&a, true);
    assert!(mirrored.iter().zip(&b).all(|(x, y)| near(*x, *y)), "las cejas quedan en espejo");
}

#[test]
fn rastreo_malla_y_suavizado() {
    use livevt2d::tracking::{self, Controls};
    let o = tracking::openseeface_outline(include_bytes!("datos/osf_reposo.bin")).unwrap();
    assert_eq!(o.points.len(), tracking::OUTLINE_POINTS);
    assert!(o.size.x > 0.0 && o.size.y > 0.0);
    assert!(tracking::OUTLINE.iter().all(|p| p.0.iter().all(|&n| n < tracking::OUTLINE_POINTS)));

    let mut line = String::from("LVT1 0 0 0 1 1 0 0 0 0 0 0 0");
    assert!(tracking::helper_outline(line.as_bytes()).is_none(), "ayudante anterior: sin malla");
    line += " 640 480";
    for n in 0..tracking::OUTLINE_POINTS {
        line += &format!(" {n} {}", n * 2);
    }
    let o = tracking::helper_outline(line.as_bytes()).unwrap();
    assert_eq!((o.size.x, o.points[67].y), (640.0, 134.0));
    assert!(tracking::parse_helper(line.as_bytes()).is_some());

    assert_eq!(tracking::join_eyes([0.4, 0.2]), [0.3, 0.3]);
    assert_eq!(tracking::join_eyes([1.0, 0.1]), [1.0, 0.1], "un guiño claro se respeta");
    assert!(tracking::response_time(0.4, 0.2) > tracking::response_time(0.4, 0.033));
    let c = Controls { turn: 0.8, mouth: 0.5, ..Controls::default() };
    let louder = tracking::amplify(c, 2.0);
    assert_eq!((louder.turn, louder.mouth), (1.0, 0.5));
}

#[test]
fn dividir_piezas_sueltas_en_capas() {
    use livevt2d::{model::*, zone};
    // Un aro con un punto dentro, y una barra aparte.
    let (w, h) = (80usize, 40usize);
    let solid: Vec<bool> = (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            let ring = (2..=34).contains(&x) && (2..=34).contains(&y) && !((6..=30).contains(&x) && (6..=30).contains(&y));
            let dot = (16..=20).contains(&x) && (16..=20).contains(&y);
            let bar = (45..=75).contains(&x) && (10..=14).contains(&y);
            ring || dot || bar
        })
        .collect();
    let pieces = zone::islands(&solid, w, h, 1, 4);
    assert_eq!(pieces.len(), 3, "aro, barra y punto");
    for i in 0..w * h {
        if solid[i] {
            let p = v2((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            assert!(pieces.iter().any(|poly| zone::inside(poly, p)), "píxel fuera en {p:?}");
        }
    }
    assert!(pieces[1..].iter().all(|p| !zone::inside(p, v2(4.0, 4.0))));

    let mut m = Model::default();
    let eyes = m.add("cosas", false);
    m.get_mut(eyes).unwrap().set_flip(true, false);
    let before = m.world(eyes).apply(v2(60.0, 12.0));
    let ids = m.split_layer(eyes, pieces);
    assert_eq!(ids.len(), 3);
    assert!(ids.contains(&eyes));
    assert_eq!(m.get(ids[0]).unwrap().name, "cosas 1");
    for &id in &ids {
        assert_eq!(m.get(id).unwrap().parent, None, "quedan sueltas");
        assert!(near(m.world(id).apply(v2(60.0, 12.0)), before), "nada se mueve");
        assert!(!m.get(id).unwrap().clip.is_empty());
    }
    // El punto se recorta del aro, que lo rodea.
    assert_eq!(m.holes(eyes).len(), 2);
}

#[test]
fn escalar_desde_un_tirador_y_16_direcciones() {
    use livevt2d::math::{self, mirror, Xf};
    let one = v2(1.0, 1.0);
    let (min, size) = (v2(10.0, 20.0), v2(40.0, 20.0));
    // Lado derecho: solo cambia el ancho y la izquierda queda fija.
    let (k, anchor) = math::scale_factors(min, size, v2(1.0, 0.5), v2(90.0, 99.0), false, true, one);
    assert_eq!((k, anchor), (v2(2.0, 1.0), v2(10.0, 30.0)));
    // Con Mayús crece desde el centro.
    let (k, anchor) = math::scale_factors(min, size, v2(1.0, 0.5), v2(70.0, 30.0), true, true, one);
    assert_eq!((k, anchor), (v2(2.0, 1.0), v2(30.0, 30.0)));
    // Esquina: proporcional salvo que se pida libre.
    let (k, _) = math::scale_factors(min, size, v2(1.0, 1.0), v2(90.0, 60.0), false, true, one);
    assert!((k.x - 2.0).abs() < 1e-4 && k.x == k.y);
    let (k, _) = math::scale_factors(min, size, v2(1.0, 1.0), v2(90.0, 30.0), false, false, one);
    assert_eq!(k, v2(2.0, 0.5));

    let xf = Xf { t: v2(3.0, 4.0), rot: 0.7, scale: 2.0, flip: v2(-1.5, 0.5) };
    assert!(near(xf.inverse(xf.apply(v2(5.0, -6.0))), v2(5.0, -6.0)));
    assert_eq!(xf.handedness(), -1.0);
    assert_eq!(mirror(v2(1.0, 1.0), xf.flip), v2(-1.5, 0.5));

    let d = math::snap16(v2(10.0, 1.0));
    assert!(near(d, v2(10.0, 0.0)));
    let d = math::snap16(v2(10.0, 9.0));
    assert!((d.x - d.y).abs() < 1e-3);
    assert_eq!(math::pixel_zoom(3.4, 1.0), 3.0);
    assert_eq!(math::pixel_zoom(0.4, 1.0), 0.4);
}

#[test]
fn simetria_al_deformar_y_estirado_guardado() {
    use livevt2d::{model::*, project, zone};
    let steps = zone::symmetric_steps(&[0], 0, v2(2.0, 3.0));
    assert_eq!(steps, vec![(0, v2(2.0, 3.0)), (4, v2(-2.0, 3.0))]);
    assert_eq!(zone::symmetric_steps(&[2], 2, v2(2.0, 3.0)), vec![(2, v2(0.0, 3.0))]);
    let mut warp = vec![v2(0.0, 0.0); zone::WARP_COLS * zone::WARP_ROWS];
    warp[0] = v2(5.0, 1.0);
    assert_eq!(zone::mirror_half(&warp, true)[4], v2(-5.0, 1.0));
    assert_eq!(zone::mirror_half(&warp, false)[0], v2(0.0, 0.0));

    let mut m = Model::default();
    let id = m.add("boca", false);
    m.get_mut(id).unwrap().stretch = v2(1.5, 0.75);
    let mut pose = Pose::default();
    pose.stretch = v2(2.0, 1.0);
    m.expressions.push(Expression { name: "ancha".into(), key: 0, mods: 0, poses: vec![(id, pose)], variants: Vec::new() });
    let text = project::save(&m, &[]);
    let loaded = project::load(&text).unwrap().0;
    assert_eq!(loaded.layers[0].stretch, v2(1.5, 0.75));
    assert_eq!(loaded.expressions[0].pose(id).unwrap().stretch, v2(2.0, 1.0));
    assert_eq!(m.posed_world(id, &vec![(0, 0.5)]).flip, v2(2.25, 0.75));
}

#[test]
fn plegar_ocultar_y_partes_de_varias_capas() {
    use livevt2d::{model::*, project};
    let mut m = Model::default();
    let white = m.add("blanco", false);
    let lashes = m.add("pestañas", false);
    let pupil = m.add("pupila", false);
    let group = m.assign_roles(&[white, lashes], Role::EyeOpen, Side::Left).unwrap();
    assert_eq!(m.effective(white), (Role::EyeOpen, Side::Left));
    assert_eq!(m.effective(lashes), (Role::EyeOpen, Side::Left));
    m.assign_role(pupil, Role::Pupil, Side::Left);
    let mut mask = m.mask_of(pupil);
    mask.sort();
    assert_eq!(mask, vec![white, lashes]);

    let before = m.clone();
    m.toggle_folded(group);
    assert!(m == before, "plegar no cuenta como cambio");
    assert!(m.rows().iter().all(|r| r.0 != white) && m.tree().iter().any(|r| r.0 == white));
    assert!(!m.toggle_hidden(&[group]));
    assert!(!m.is_visible(lashes));
    assert!(m.toggle_hidden(&[group]));

    m.assign_role(white, Role::FaceStill, Side::Both);
    let loaded = project::load(&project::save(&m, &[])).unwrap().0;
    assert_eq!(loaded.folded.0, vec![group]);
    assert_eq!(loaded.get(white).unwrap().role, Role::FaceStill);
}

#[test]
fn versiones_y_respuesta_de_github() {
    use livevt2d::update::*;
    assert!(newer("v0.13.0", "0.12.0") && newer("v0.12.1", "0.12.0") && newer("1.0", "0.99.9"));
    assert!(!newer("v0.12.0", "0.12.0") && !newer("v0.9.0", "0.12.0") && !newer("v0.12", "0.12.0"));
    let json = r#"{"tag_name": "v0.13.0", "assets": [{"browser_download_url": "https://x/notas.txt"}, {"browser_download_url": "https://x/LiveVT2d-windows.zip"}]}"#;
    assert_eq!(json_string(json, "tag_name").as_deref(), Some("v0.13.0"));
    assert_eq!(zip_link(json).as_deref(), Some("https://x/LiveVT2d-windows.zip"));
    assert_eq!(zip_link(r#"{"assets": []}"#), None);
}

#[test]
fn buscar_rastreadores_y_leer_camaras() {
    use livevt2d::scan::*;
    let dir = std::env::temp_dir().join(format!("lvt_scan_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let deep = dir.join("a").join("b").join("c");
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::create_dir_all(dir.join(".oculta")).unwrap();
    std::fs::write(deep.join("FaceTracker.exe"), b"").unwrap();
    std::fs::write(dir.join("a").join("LiveVT2d-mediapipe.exe"), b"").unwrap();
    std::fs::write(dir.join(".oculta").join("facetracker.exe"), b"").unwrap();
    let names = ["facetracker.exe", "LiveVT2d-mediapipe.exe"];
    let found = find_all(&dir, &names, 8);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().any(|f| f.0 == 0 && f.1.ends_with("FaceTracker.exe")));
    assert!(found.iter().any(|f| f.0 == 1));
    assert!(find_all(&dir, &names, 1).iter().all(|f| f.0 == 1), "la profundidad limita");
    assert!(find_file(&dir, "facetracker.exe").is_some());
    let _ = std::fs::remove_dir_all(&dir);

    let list = parse_cameras("Available cameras:\n0: Integrated Webcam\n1: OBS Virtual Camera\nruido: x\n1: repetida\n");
    assert_eq!(list, vec![(0, "Integrated Webcam".to_string()), (1, "OBS Virtual Camera".to_string())]);
    assert!(parse_cameras("").is_empty());
}

#[test]
fn pelo_accesorios_cuello_y_campos_nuevos() {
    let mut m = Model::default();
    let g = m.add("Pelo", true);
    let hair = m.add("Flequillo", false);
    let acc = m.add("Lazo", false);
    let neck = m.add("Cuello", false);
    let torso = m.add("Torso", false);
    for id in [hair, acc] {
        m.get_mut(id).unwrap().group = Some(g);
    }
    m.assign_role(hair, Role::HairBangs, Side::Both);
    m.assign_role(acc, Role::AccHead, Side::Both);
    m.assign_role(neck, Role::Neck, Side::Both);
    m.assign_role(torso, Role::Torso, Side::Both);
    assert!(Role::HairBangs.is_hair() && Role::AccHead.is_accessory());
    assert_eq!(m.get(acc).unwrap().parent, Some(hair));
    assert_eq!(m.host_of(acc), Some(hair));
    // Todos los roles tienen nombre y no se repiten.
    let mut names: Vec<_> = Role::ALL.iter().map(|r| r.name()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), Role::ALL.len());
    // El flequillo sigue del todo a la cabeza; el cuello más que el torso.
    let head = Bone { name: "c".into(), kind: BoneKind::Head, joint: v2(0.0, 0.0), tip: v2(0.0, -10.0), layers: vec![], parent: None, color: 0, channel: 0, reach: 0.0, ..Bone::default() };
    let (wn, wt, wh) = (m.bone_weight(&head, neck), m.bone_weight(&head, torso), m.bone_weight(&head, hair));
    assert!(wn > wt && wt > 0.0 && wh == 1.0);
    // Campos nuevos en el proyecto.
    {
        let l = m.get_mut(hair).unwrap();
        l.chain_phys = true;
        l.chain_reach = 42.0;
        l.is_mask = true;
    }
    let (m2, _) = project::load(&project::save(&m, &[])).unwrap();
    let l = m2.get(hair).unwrap();
    assert!(l.chain_phys && l.is_mask && l.chain_reach == 42.0);
    assert_eq!(l.role, Role::HairBangs);
}

#[test]
fn pecho_suelto_con_contorno_se_dibuja() {
    let mut m = Model::default();
    let a = m.add("Pecho", false);
    m.assign_role(a, Role::Chest, Side::Both);
    m.get_mut(a).unwrap().clip = vec![v2(0.0, 0.0), v2(10.0, 0.0), v2(10.0, 10.0)];
    assert!(!m.is_chest_zone(a));
}

#[test]
fn malla_tinte_y_medidas() {
    use livevt2d::perf;
    // Malla automática entre 8 y 40, y manual si se fija.
    assert_eq!(sim::grid_for([0, 0], v2(100.0, 1000.0)), (8, 40));
    assert_eq!(sim::grid_for([12, 0], v2(400.0, 400.0)), (12, 20));
    let (nx, ny) = (5, 3);
    let verts = sim::mesh_reach(v2(0.0, 0.0), v2(50.0, 30.0), &[], &[], &[], 0.0, (nx, ny));
    assert_eq!(verts.len(), (nx + 1) * (ny + 1));
    assert_eq!(sim::triangles_dim((nx, ny)).len(), nx * ny * 2);
    let uv = sim::hit_uv_dim(v2(25.0, 15.0), &verts, (nx, ny)).unwrap();
    assert!((uv.x - 0.5).abs() < 1e-3 && (uv.y - 0.5).abs() < 1e-3);
    // Campos nuevos en el proyecto.
    let mut m = Model::default();
    let a = m.add("a", false);
    {
        let l = m.get_mut(a).unwrap();
        l.grid = [10, 7];
        l.tint = [10, 20, 30];
        l.colorize = 0.5;
        l.color = [1, 2, 3];
    }
    let (m2, _) = project::load(&project::save(&m, &[])).unwrap();
    let l = m2.get(a).unwrap();
    assert_eq!((l.grid, l.tint, l.colorize, l.color), ([10, 7], [10, 20, 30], 0.5, [1, 2, 3]));
    // /proc/<pid>/stat con espacios en el nombre.
    let stat = "42 (mi app (x)) S 1 2 3 4 5 6 7 8 9 10 100 50 0 0 20 0 1";
    assert_eq!(perf::parse_stat_ticks(stat), Some(150));
    let mut sampler = perf::Sampler::default();
    let u = sampler.update();
    assert!(u.memory_mb >= 0.0);
}

#[test]
fn variaciones_mezcla_y_proyecto() {
    use livevt2d::model::VAR0;
    let mut m = Model::default();
    let eye = m.add("Ojo", true);
    let a = m.add("Párpado", false);
    m.prepare_variations(eye);
    m.prepare_variations(eye);
    assert_eq!(m.prepared, vec![eye]);
    let half = m.add_variation(eye, "Entreabierto", None);
    let shut = m.add_variation(eye, "Cerrado", None);
    m.variations[half].expr.pose_mut(a).pos = v2(0.0, 4.0);
    m.variations[shut].expr.pose_mut(a).pos = v2(0.0, 10.0);
    m.variations[shut].expr.pose_mut(a).visible = Some(false);
    // Sin variación activa no cambia nada.
    assert!(m.variation_blend(&[]).is_empty());
    m.set_active_variation(eye, Some(half));
    let blend = m.variation_blend(&[]);
    assert_eq!(blend, vec![(VAR0 + half, 1.0)]);
    assert_eq!(m.pose_of(a, &blend).pos, v2(0.0, 4.0));
    // Una expresión que elige otra variación la mezcla en proporción a su peso.
    m.expressions.push(Expression { name: "dormir".into(), variants: vec![(eye, shut)], ..Expression::default() });
    let mixed = m.variation_blend(&[(0, 0.5)]);
    assert_eq!(mixed, vec![(VAR0 + half, 0.5), (VAR0 + shut, 0.5)]);
    let pose = m.pose_of(a, &mixed);
    assert!((pose.pos.y - 7.0).abs() < 1e-4);
    let full = m.variation_blend(&[(0, 1.0)]);
    assert_eq!(full, vec![(VAR0 + shut, 1.0)]);
    assert!(!m.visible_in(a, &full));
    // Guardar y cargar.
    let (m2, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!(m2.prepared, vec![eye]);
    assert_eq!(m2.variations.len(), 2);
    assert_eq!(m2.variations[shut].expr.name, "Cerrado");
    assert_eq!(m2.var_active, vec![(eye, half)]);
    assert_eq!(m2.expressions[0].variants, vec![(eye, shut)]);
    assert_eq!(m2.variations[half].expr.pose(a).unwrap().pos, v2(0.0, 4.0));
    // Borrar una variación reajusta los índices.
    let mut m3 = m2.clone();
    m3.remove_variation(half);
    assert_eq!(m3.variations.len(), 1);
    assert!(m3.var_active.is_empty());
    assert_eq!(m3.expressions[0].variants, vec![(eye, 0)]);
    m3.unprepare_variations(eye);
    assert!(m3.prepared.is_empty() && m3.variations.is_empty());
}

#[test]
fn variacion_como_capas_y_mascara_dibujada() {
    let mut m = Model::default();
    let g = m.add("Ojo", true);
    let a = m.add("Párpado", false);
    m.attach(a, None, Some(g));
    m.prepare_variations(g);
    let k = m.add_variation(g, "Cerrado", None);
    m.variations[k].expr.pose_mut(a).pos = v2(0.0, 10.0);
    m.variations[k].expr.pose_mut(a).visible = Some(false);
    let before = m.layers.len();
    let root = m.variation_as_layers(k).unwrap();
    assert_eq!(m.layers.len(), before + 2);
    assert_eq!(m.get(root).unwrap().name, "Cerrado");
    let inner: Vec<_> = m.layers.iter().filter(|l| l.group == Some(root)).collect();
    assert_eq!(inner.len(), 1);
    assert_eq!(inner[0].name, "Párpado_Cerrado");
    assert!(!inner[0].visible);
    assert_eq!(inner[0].pos.y, m.get(a).unwrap().pos.y + 10.0);
    // El original no cambia.
    assert_eq!(m.get(a).unwrap().name, "Párpado");
    // Una capa suelta toma el nombre de la variación.
    let solo = m.add("Boca", false);
    m.prepare_variations(solo);
    let k2 = m.add_variation(solo, "Vocal O", None);
    let copy = m.variation_as_layers(k2).unwrap();
    assert_eq!(m.get(copy).unwrap().name, "Vocal O");
    // Máscara dibujada.
    let mask = m.add_mask_zone(solo, vec![v2(0.0, 0.0), v2(10.0, 0.0), v2(5.0, 8.0)]).unwrap();
    let l = m.get(mask).unwrap();
    assert!(l.is_mask && !l.visible && !l.cut);
    assert_eq!(l.name, "Máscara 1");
}

#[test]
fn variacion_funcion_y_proyecto() {
    use livevt2d::model::VarUse;
    let mut m = Model::default();
    let eye = m.add("Ojo", true);
    m.prepare_variations(eye);
    let k = m.add_variation(eye, "Sorpresa", None);
    assert_eq!(m.variations[k].function, VarUse::None);
    m.set_variation_use(k, VarUse::Face);
    assert!(m.expressions.is_empty());
    let e = m.expression_for_variation(k).unwrap();
    assert_eq!(m.expressions[e].name, "Sorpresa");
    assert_eq!(m.expressions[e].variants, vec![(eye, k)]);
    // Repetir no duplica la expresión.
    assert_eq!(m.expression_for_variation(k), Some(e));
    assert_eq!(m.expressions.len(), 1);
    let h = m.add_variation(eye, "Entreabierto", None);
    let c = m.add_variation(eye, "Cerrado", None);
    m.set_variation_use(h, VarUse::Phase);
    m.set_variation_use(c, VarUse::Phase);
    assert_eq!(m.phase_of(h), Some((2, 3)));
    assert_eq!(m.phase_of(c), Some((3, 3)));
    assert_eq!(m.phase_of(k), None);
    let (m2, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!(m2.variations[c].function, VarUse::Phase);
    assert_eq!(m2.variations[k].function, VarUse::Face);
}

#[test]
fn calibracion_avanzada_ojos_y_boca() {
    use livevt2d::tracking::{self, Extremes, Recorder, Sample, Scales};
    let neutral = Sample { eye_r: 0.8, eye_l: 0.8, mouth_open: 0.05, ..Sample::default() };
    // Sin calibrar, un ojo que solo baja a 0.5 nunca llega a cerrarse del todo.
    let low = Sample { eye_r: 0.5, eye_l: 0.5, ..neutral };
    assert!(tracking::controls(&low, &neutral, false).eyes[0] < 1.0);
    // Cada ojo por separado: el derecho llega a 0.5 cerrado, el izquierdo a 0.3.
    let mut ex = Extremes::default();
    ex.poses[1] = Some(Sample { eye_r: 0.5, ..neutral });
    ex.poses[3] = Some(Sample { eye_l: 0.3, ..neutral });
    let k = Scales::build(&neutral, &ex);
    let closed = Sample { eye_r: 0.5, eye_l: 0.3, ..neutral };
    assert_eq!(tracking::controls_with(&closed, &neutral, &k, false).eyes, [1.0, 1.0]);
    // A mitad de camino cada ojo marca la mitad de su propio recorrido.
    let mid = Sample { eye_r: 0.65, eye_l: 0.55, ..neutral };
    let c = tracking::controls_with(&mid, &neutral, &k, false);
    assert!((c.eyes[0] - 0.5).abs() < 1e-4 && (c.eyes[1] - 0.5).abs() < 1e-4);
    assert_eq!(tracking::controls_with(&neutral, &neutral, &k, false).eyes, [0.0, 0.0]);
    // Un ojo abierto grabado cambia el reposo de ese ojo.
    ex.poses[0] = Some(Sample { eye_r: 0.9, ..neutral });
    let k = Scales::build(&neutral, &ex);
    assert_eq!(tracking::controls_with(&Sample { eye_r: 0.9, ..neutral }, &neutral, &k, false).eyes[0], 0.0);
    // Boca: abrirla hasta 0.3 es abrirla del todo.
    ex.poses[4] = Some(Sample { mouth_open: 0.3, ..neutral });
    let k = Scales::build(&neutral, &ex);
    let open = tracking::controls_with(&Sample { mouth_open: 0.3, ..neutral }, &neutral, &k, false);
    assert!((open.mouth - 1.0).abs() < 1e-4);
    // Guardar y leer.
    assert_eq!(Extremes::from_text(&ex.to_text()), ex);
    // El grabador espera, promedia y termina.
    let mut r = Recorder::new(0);
    let mut done = None;
    for _ in 0..200 {
        if let Some(s) = r.add(low) {
            done = Some(s);
            break;
        }
    }
    assert!((done.unwrap().eye_r - 0.5).abs() < 1e-4);
}

#[test]
fn pasos_del_ojo_y_cosas_del_cuerpo() {
    use livevt2d::model::{Face, Physics, Role, Side};
    let mut m = Model::default();
    for r in [Role::EyeOpen, Role::EyeHalf1, Role::EyeHalf2, Role::EyeClosed] {
        let id = m.add("ojo", false);
        m.assign_role(id, r, Side::Left);
    }
    let f = |c: f32| m.eye_frame(Side::Left, c).unwrap();
    assert_eq!(f(0.1), Role::EyeOpen);
    assert_eq!(f(0.3), Role::EyeHalf1);
    assert_eq!(f(0.6), Role::EyeHalf2);
    assert_eq!(f(0.85), Role::EyeClosed);
    // Dientes y lengua se esconden con la boca cerrada.
    let closed = m.add("boca", false);
    m.assign_role(closed, Role::MouthClosed, Side::Both);
    let open = m.add("boca abierta", false);
    m.assign_role(open, Role::MouthOpen, Side::Both);
    let teeth = m.add("dientes", false);
    m.assign_role(teeth, Role::TeethTop, Side::Both);
    let mut face = Face::default();
    assert!(!m.is_shown(teeth, face));
    face.mouth_open = true;
    assert!(m.is_shown(teeth, face));
    // Varios anclajes repartidos por el borde superior.
    let mut p = Physics::hanging(v2(50.0, 0.0), v2(0.0, 0.0), v2(100.0, 40.0));
    p.spread(5, v2(0.0, 0.0), v2(100.0, 40.0), false);
    assert_eq!(p.points.len(), 5);
    assert!(p.points[0].0.x < p.points[4].0.x && p.points[2].0.x == 50.0);
    assert!(p.points.iter().all(|(a, e)| e.y > a.y));
    // Desde la base la cuerda sube: la punta libre queda arriba.
    p.spread(2, v2(0.0, 0.0), v2(100.0, 40.0), true);
    assert!(p.points.iter().all(|(a, e)| e.y < a.y));
}

#[test]
fn varias_cuerdas_no_rasgan_la_imagen() {
    use livevt2d::sim::hang;
    // Dos cuerdas verticales; la de la izquierda gira mucho y la otra no se mueve.
    let rest = [[v2(0.0, 0.0), v2(0.0, 50.0), v2(0.0, 100.0)], [v2(100.0, 0.0), v2(100.0, 50.0), v2(100.0, 100.0)]];
    let turned = |r: &[livevt2d::math::V2; 3], a: f32| [r[0], r[0] + v2(0.0, 50.0).rot(a), r[0] + v2(0.0, 100.0).rot(a)];
    let live = [turned(&rest[0], 0.9), rest[1]];
    let mut worst: f32 = 0.0;
    for i in 0..100 {
        let a = hang(v2(i as f32, 80.0), &rest, &live);
        let b = hang(v2(i as f32 + 1.0, 80.0), &rest, &live);
        worst = worst.max((a - b).len());
    }
    // Vecinos a 1 unidad no se separan más de unas pocas unidades.
    assert!(worst < 6.0, "salto entre cuerdas: {worst}");
    // Y nada sale disparado.
    for i in 0..40 {
        let p = v2(-200.0 + i as f32 * 12.0, 90.0);
        assert!((hang(p, &rest, &live) - p).len() <= 100.0 * 1.3 + 1e-3);
    }
}

#[test]
fn el_pelo_no_sale_volando_con_saltos_del_rastreo() {
    use livevt2d::math::{v2, Xf};
    use livevt2d::model::Physics;
    use livevt2d::sim::{self, Rope};
    let ph = Physics { stiffness: 0.6, damping: 0.5, gravity: 0.0, inertia: 0.5, speed: 1.0, wind: 0.0, ..Default::default() };
    let rest = [v2(0.0, 0.0), v2(0.0, 75.0), v2(0.0, 150.0)];
    let mut rope = Rope::default();
    let mut worst: f32 = 0.0;
    for s in 0..1200 {
        // cabeza que salta de golpe 12 veces por segundo, girando mucho
        let q = (s / 10) as f32;
        let a = 1.2 * (q * 1.7).sin();
        let world = Xf { t: v2(150.0 * (q * 2.3).sin(), 60.0 * (q * 1.1).cos()), rot: a, scale: 1.0, flip: v2(1.0, 1.0) };
        let live = rope.step(world, &rest, &ph);
        let tip = live[2];
        assert!(tip.x.is_finite() && tip.y.is_finite());
        let moved = sim::hang(v2(0.0, 150.0), &[rest], &[[live[0], live[1], live[2]]]);
        worst = worst.max((moved - v2(0.0, 150.0)).len());
    }
    assert!(worst < 150.0 * 1.3, "el pelo se desplazó {worst}");
}

#[test]
fn parametros_mezclan_las_fases_con_el_rastreo() {
    use livevt2d::model::{phase_weights, Param, VarUse, VAR0};
    use livevt2d::tracking::{Channel, Controls};
    let w = phase_weights(3, 0.25);
    assert_eq!(w.len(), 2);
    assert!((w[0].1 - 0.5).abs() < 1e-5 && (w[1].1 - 0.5).abs() < 1e-5 && w[1].0 == 1);
    assert_eq!(phase_weights(3, 1.0)[1], (2, 1.0));
    let mut m = Model::default();
    let eye = m.add("ojo", false);
    m.prepare_variations(eye);
    let a = m.add_variation(eye, "medio", None);
    let b = m.add_variation(eye, "cerrado", None);
    m.set_variation_use(a, VarUse::Phase);
    m.set_variation_use(b, VarUse::Phase);
    m.params.push(Param { root: eye, channel: Channel::EyeLeft, invert: false });
    let mut c = Controls::default();
    assert!(m.variation_blend_live(&[], Some(&c)).is_empty());
    c.eyes[0] = 0.75;
    let blend = m.variation_blend_live(&[], Some(&c));
    assert_eq!(blend.len(), 2);
    assert!(blend.iter().any(|&(e, w)| e == VAR0 + a && (w - 0.5).abs() < 1e-5));
    assert!(blend.iter().any(|&(e, w)| e == VAR0 + b && (w - 0.5).abs() < 1e-5));
    c.eyes[0] = f32::NAN;
    assert!(m.variation_blend_live(&[], Some(&c)).is_empty());
    let text = livevt2d::project::save(&m, &[]);
    let (back, _) = livevt2d::project::load(&text).unwrap();
    assert_eq!(back.params, m.params);
    m.unprepare_variations(eye);
    assert!(m.params.is_empty());
}

#[test]
fn brazos_siguen_los_puntos_del_cuerpo() {
    use livevt2d::tracking::{arm_angles, ease_angle, parse_body};
    // Brazo izquierdo de la cámara: cuelga recto. Derecho: el codo sale hacia la derecha de la imagen.
    let text = "LVB1 100 100 100 200 100 300 1  400 100 500 100 600 100 1";
    let body = parse_body(text.as_bytes()).unwrap();
    assert!(parse_body(b"LVB1 1 2 3").is_none() && parse_body(b"LVT1 0").is_none());
    let (up, fore) = arm_angles(&body, false, false).unwrap();
    assert!(up.abs() < 1e-4 && fore.abs() < 1e-4);
    // Sin espejo, el brazo de la derecha de la pantalla es el de la derecha de la imagen.
    let (up, _) = arm_angles(&body, true, false).unwrap();
    assert!((up + std::f32::consts::FRAC_PI_2).abs() < 1e-3, "{up}");
    // Con espejo cambia de lado y de sentido de giro.
    let (up, _) = arm_angles(&body, false, true).unwrap();
    assert!((up - std::f32::consts::FRAC_PI_2).abs() < 1e-3, "{up}");
    let hidden = parse_body("LVB1 0 0 0 0 0 0 0  0 0 0 0 0 0 0".as_bytes()).unwrap();
    assert!(arm_angles(&hidden, true, false).is_none());
    assert!(ease_angle(0.0, 1.0, 0.1, 0.1) > 0.5 && ease_angle(0.0, 1.0, 0.1, 0.1) < 1.0);
}

#[test]
fn la_copia_de_la_variacion_queda_donde_se_ve_en_el_editor() {
    use livevt2d::model::VAR0;
    let mut m = Model::default();
    let head = m.add("Cabeza", false);
    m.get_mut(head).unwrap().pos = v2(30.0, 40.0);
    m.get_mut(head).unwrap().rot = 0.3;
    let g = m.add("Ojo", true);
    m.attach(g, Some(head), None);
    let a = m.add("Párpado", false);
    m.attach(a, None, Some(g));
    m.get_mut(a).unwrap().pos = v2(5.0, 6.0);
    m.get_mut(a).unwrap().pivot = v2(10.0, 4.0);
    m.prepare_variations(g);
    let k = m.add_variation(g, "Cerrado", None);
    {
        let p = m.variations[k].expr.pose_mut(g);
        p.pos = v2(7.0, -3.0);
        p.rot = 0.4;
        p.scale = 1.3;
    }
    {
        let p = m.variations[k].expr.pose_mut(a);
        p.pos = v2(2.0, 9.0);
        p.rot = -0.2;
        p.stretch = v2(1.5, 0.5);
    }
    let blend = [(VAR0 + k, 1.0)];
    let want = m.posed_world(a, &blend);
    let root = m.variation_as_layers(k).unwrap();
    let copy = m.layers.iter().find(|l| l.group == Some(root)).unwrap().id;
    let got = m.world(copy);
    for p in [v2(0.0, 0.0), v2(20.0, 11.0)] {
        let (x, y) = (want.apply(p), got.apply(p));
        assert!((x - y).len() < 1e-3, "{x:?} {y:?}");
    }
}

#[test]
fn variacion_en_expresion_existente_y_tipo_de_gesto() {
    use livevt2d::model::{VarKind, VarUse, VAR0};
    use livevt2d::tracking::Controls;
    let mut m = Model::default();
    let mouth = m.add("Boca", false);
    m.prepare_variations(mouth);
    let a = m.add_variation(mouth, "Abierta", None);
    let b = m.add_variation(mouth, "Otra", None);
    m.set_variation_use(a, VarUse::Face);
    m.set_variation_use(b, VarUse::Face);
    m.expressions.push(livevt2d::model::Expression { name: "Sorpresa".into(), ..Default::default() });
    assert!(m.assign_variation_to_expression(a, 0));
    assert!(m.assign_variation_to_expression(b, 0));
    // Reemplaza la que ya había para ese elemento.
    assert_eq!(m.expressions[0].variants, vec![(mouth, b)]);
    assert_eq!(m.expressions_using(b), vec![0]);
    m.variations[a].kind = VarKind::MouthOpen;
    m.variations[b].kind = VarKind::Smile;
    let mut c = Controls::default();
    assert!(m.variation_blend_live(&[], Some(&c)).is_empty());
    c.mouth = 0.9;
    assert_eq!(m.variation_blend_live(&[], Some(&c)), vec![(VAR0 + a, 1.0)]);
    c.smile = 0.9;
    assert_eq!(m.variation_blend_live(&[], Some(&c)).len(), 2);
    // Una expresión activa que elige otra variación manda.
    assert_eq!(m.variation_blend_live(&[(0, 1.0)], Some(&c)), vec![(VAR0 + b, 1.0)]);
    let (back, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!(back.variations[a].kind, VarKind::MouthOpen);
    assert_eq!(back.variations[b].kind, VarKind::Smile);
}

#[test]
fn idiomas_traducen_y_conservan_atajos() {
    use livevt2d::i18n::{translate, Language};
    assert_eq!(translate(Language::Es, "Archivo"), "Archivo");
    assert_eq!(translate(Language::En, "Archivo"), "File");
    assert_eq!(translate(Language::Ja, "Capas"), "レイヤー");
    assert_eq!(translate(Language::Fr, "Guardar  (Ctrl+S)"), "Enregistrer  (Ctrl+S)");
    assert_eq!(translate(Language::Ko, "texto sin traducir"), "texto sin traducir");
    assert_eq!(Language::from_code("pt"), Language::Pt);
    assert_eq!(Language::from_code("??"), Language::Es);
    for l in Language::ALL {
        assert!(!translate(l, "Variaciones").is_empty());
    }
}

#[test]
fn traducciones_completas_y_sin_huecos() {
    let tsv = include_str!("../src/idiomas.tsv");
    let mut count = 0;
    for line in tsv.lines().filter(|l| !l.trim().is_empty()) {
        let cells: Vec<&str> = line.split('|').collect();
        assert_eq!(cells.len(), 7, "{line}");
        assert!(cells.iter().all(|c| !c.trim().is_empty()), "{line}");
        count += 1;
    }
    assert!(count > 350);
}

#[test]
fn lo_borrado_de_una_capa_se_guarda() {
    let mut m = Model::default();
    let id = m.add("fondo quitado", false);
    let mask: Vec<bool> = (0..60).map(|i| i % 7 < 3).collect();
    m.get_mut(id).unwrap().erased = livevt2d::magic::Erased::from_mask(&mask, 10, 6);
    let (m2, _) = project::load(&project::save(&m, &[])).unwrap();
    let e = m2.get(id).unwrap().erased.as_ref().expect("se conserva");
    assert_eq!((e.w, e.h), (10, 6));
    assert_eq!(e.to_mask(), mask);
}

#[test]
fn huesos_con_padre_orden_e_ignorar() {
    let mut m = Model::default();
    let hand = m.add("mano", false);
    let other = m.add("otra", false);
    let bone = |name: &str, layers: Vec<u32>, parent: Option<usize>| Bone {
        name: name.into(),
        kind: BoneKind::Free,
        joint: v2(0.0, 0.0),
        tip: v2(0.0, -10.0),
        layers,
        parent,
        color: 2,
        channel: 0,
        reach: 0.0,
        ..Bone::default()
    };
    // 0 brazo (sin capas), 1 mano (hijo de 0, mueve la mano), 2 suelto.
    m.bones = vec![bone("brazo", vec![other], None), bone("mano", vec![hand], Some(0)), bone("suelto", vec![], None)];
    // La mano la mueven su hueso y, detrás, el del brazo (hijos antes que padres).
    let stack: Vec<usize> = m.bone_stack(hand).iter().map(|s| s.0).collect();
    assert_eq!(stack, [1, 0]);
    assert_eq!(m.bone_depth(1), 1);
    assert!(m.bone_under(1, 0) && !m.bone_under(0, 1));
    // Ignorar huesos: la capa queda quieta.
    m.no_bones.push(hand);
    assert!(m.bone_stack(hand).is_empty());
    let (back, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!(back, m);
    assert_eq!(back.bones[1].parent, Some(0));
    assert_eq!(back.bones[1].color, 2);
    assert_eq!(back.no_bones, vec![hand]);
    // Cambiar de sitio conserva los padres.
    m.swap_bones(0, 2);
    assert_eq!(m.bones[1].parent, Some(2));
    assert_eq!(m.bones[2].name, "brazo");
    // Quitar el padre: el hijo pasa al abuelo (ninguno) y los índices se corrigen.
    m.remove_bone(2);
    assert_eq!(m.bones.len(), 2);
    assert_eq!(m.bones[1].parent, None);
    m.bones[0].parent = Some(1);
    m.remove_bone(0);
    assert_eq!(m.bones[0].parent, None);
}

#[test]
fn hueso_de_rastreo_desliza_y_se_guarda() {
    let mut m = Model::default();
    let lip = m.add("labio", false);
    m.bones = vec![Bone {
        name: "labio".into(),
        kind: BoneKind::Track,
        joint: v2(0.0, 0.0),
        tip: v2(0.0, 20.0),
        layers: vec![lip],
        parent: None,
        color: 3,
        channel: 1,
        reach: 0.0,
        ..Bone::default()
    }];
    let b = m.bones[0].clone();
    assert!(near(b.apply(0.5, v2(5.0, 5.0)), v2(5.0, 15.0)), "toda la capa se mueve");
    let soft = Bone { reach: 40.0, ..b.clone() };
    let (near_p, far_p) = (soft.apply(1.0, v2(1.0, 0.0)), soft.apply(1.0, v2(100.0, 0.0)));
    assert!(near_p.y > 15.0 && far_p.y == 0.0, "solo deforma cerca");
    m.bones[0].reach = 40.0;
    let (back, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!(back.bones[0].channel, 1);
    assert_eq!(back.bones[0].reach, 40.0);
    assert_eq!(back, m);
}

#[test]
fn contorno_sigue_la_cara_y_se_guarda() {
    use livevt2d::tracking::face_local;
    // Una cara de 68 puntos y la misma cara movida, girada y más grande.
    let mut face: Vec<V2> = (0..68).map(|i| v2(i as f32, (i * 3 % 7) as f32)).collect();
    for i in 36..42 { face[i] = v2(100.0 + (i - 36) as f32, 100.0); }
    for i in 42..48 { face[i] = v2(140.0 + (i - 42) as f32, 100.0); }
    let a = face_local(&face).unwrap();
    let moved: Vec<V2> = face.iter().map(|p| v2(300.0 - p.y * 2.0, 50.0 + p.x * 2.0)).collect();
    let b = face_local(&moved).unwrap();
    // Girada 90° y al doble: en coordenadas de la cara los puntos coinciden.
    for (p, q) in a.iter().zip(&b) {
        assert!((p.x - q.x).abs() < 1e-3 && (p.y - q.y).abs() < 1e-3, "{p:?} {q:?}");
    }
    assert!(face_local(&face[..10]).is_none());
    // Zonas y espejo.
    assert_eq!(rig::zone_marks(2, false)[0], 36);
    assert_eq!(rig::zone_marks(2, true)[0], 42);
    assert_eq!(rig::zone_marks(0, false).len(), 10);
    // Contorno: los vértices siguen a su punto más cercano.
    let bone = Bone {
        kind: BoneKind::Contour,
        points: vec![v2(0.0, 0.0), v2(100.0, 0.0)],
        marks: vec![48, 49],
        scale: 50.0,
        ..Bone::default()
    };
    let deltas = [v2(0.0, 10.0), v2(0.0, -10.0)];
    assert!(bone.contour_shift(v2(0.0, 0.0), &deltas).y > 9.0);
    assert!(bone.contour_shift(v2(100.0, 0.0), &deltas).y < -9.0);
    assert!(bone.contour_shift(v2(50.0, 0.0), &deltas).y.abs() < 1e-3);
    assert_eq!(bone.contour_shift(v2(0.0, 0.0), &[]), v2(0.0, 0.0));
    let soft = Bone { reach: 20.0, ..bone.clone() };
    assert_eq!(soft.contour_shift(v2(50.0, 0.0), &deltas), v2(0.0, 0.0), "lejos no se mueve");
    // Se guarda con sus puntos, y las pupilas con párpados también.
    let mut m = Model::default();
    let pupil = m.add("pupila", false);
    let lid = m.add("párpado", false);
    m.bones = vec![bone];
    m.lids.push((pupil, Some(lid), None));
    let (back, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!(back, m);
    assert_eq!(back.bones[0].marks, vec![48, 49]);
    // Reordenar conserva los padres.
    let mut m = Model::default();
    let mk = |parent: Option<usize>| Bone { parent, ..Bone::default() };
    m.bones = vec![mk(None), mk(Some(0)), mk(Some(1))];
    m.reorder_bones(&[2, 1, 0]);
    assert_eq!(m.bones[0].parent, Some(1));
    assert_eq!(m.bones[1].parent, Some(2));
    assert_eq!(m.bones[2].parent, None);
    m.reorder_bones(&[0, 0, 1]);
    assert_eq!(m.bones[2].parent, None, "un orden inválido no cambia nada");
}

#[test]
fn profundidad_aplanada_y_se_guarda() {
    let mut m = Model::default();
    let eye = m.add("ojo", false);
    m.assign_role(eye, Role::EyeOpen, Side::Left);
    let full = m.turn_shift(eye, 100.0);
    assert!(full > 0.0);
    m.flat = 0.5;
    m.anchor = 0.75;
    assert!((m.turn_shift(eye, 100.0) - full * 0.5).abs() < 1e-4);
    m.flat = 1.0;
    assert_eq!(m.turn_shift(eye, 100.0), 0.0);
    let (back, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!((back.flat, back.anchor), (1.0, 0.75));
}

#[test]
fn ajustes_de_rastreo_se_guardan_y_cambian_los_valores() {
    use livevt2d::model::Tuning;
    let mut m = Model::default();
    assert_eq!(m.tune, Tuning::default());
    let eye = m.add("ojo", false);
    m.assign_role(eye, Role::EyeOpen, Side::Left);
    let normal = m.turn_shift(eye, 100.0);
    m.tune.part[1] = 0.5;
    assert!((m.turn_shift(eye, 100.0) - normal * 0.5).abs() < 1e-4, "los ojos tienen su propio multiplicador");
    m.tune.nod = 1.0;
    m.tune.neck = 0.7;
    m.bones = vec![Bone { kind: BoneKind::Head, reach: 0.5, ..Bone::default() }];
    assert_eq!(m.bones[0].limit(), 0.5);
    assert_eq!(Bone { kind: BoneKind::Head, ..Bone::default() }.limit(), 0.26);
    assert_eq!(Bone { kind: BoneKind::Brow, ..Bone::default() }.limit(), 0.5);
    let (back, _) = project::load(&project::save(&m, &[])).unwrap();
    assert_eq!(back.tune, m.tune);
    assert_eq!(back, m);
}

#[test]
fn limites_del_panel_lateral() {
    use livevt2d::math::{layers_width, panel_limits};
    let (lo, hi) = panel_limits(1600.0, 400.0, 280.0);
    assert_eq!((lo, hi), (280.0, 1200.0));
    // Ventana diminuta: nunca min > max.
    let (lo, hi) = panel_limits(500.0, 400.0, 280.0);
    assert!(lo <= hi);
    assert!(layers_width(300.0) >= 140.0 && layers_width(300.0) <= 300.0);
    assert!(layers_width(1000.0) <= 840.0);
}

#[test]
fn el_estado_de_la_interfaz_se_guarda_y_se_lee() {
    use livevt2d::uistate::UiState;
    let s = UiState { place: 2, tab: 4, panel_w: 700.0, side_w: 320.0, top_frac: 0.5, files: false, files_start: true, console: true, perf: true, tracking: false };
    assert_eq!(UiState::from_text(&s.to_text()), s);
    // Texto roto o valores absurdos no rompen nada.
    let r = UiState::from_text("place=9\npanel_w=abc\ntop_frac=7\nbasura\n");
    assert_eq!(r.place, 0);
    assert_eq!(r.panel_w, 350.0);
    assert!(r.top_frac <= 0.8);
    assert_eq!(UiState::from_text(""), UiState::default());
}

#[test]
fn las_zonas_inmunes_no_se_mueven_con_las_fisicas() {
    use livevt2d::model::Physics;
    use livevt2d::math::v2;
    let rest = [[v2(0.0, 0.0), v2(0.0, 50.0), v2(0.0, 100.0)]];
    let live = [[v2(0.0, 0.0), v2(40.0, 50.0), v2(80.0, 90.0)]];
    let mut ph = Physics::default();
    let p = v2(0.0, 90.0);
    let free = ph.hang(p, &rest, &live);
    assert!((free - p).len() > 1.0, "sin zona se mueve");
    ph.frozen.push((v2(0.0, 90.0), 20.0));
    assert_eq!(ph.hang(p, &rest, &live), p, "dentro de la zona no se mueve");
    // Lejos de la zona sigue moviéndose igual.
    let far = v2(0.0, 60.0);
    let moved = ph.hang(far, &rest, &live);
    ph.frozen.clear();
    assert_eq!(moved, ph.hang(far, &rest, &live));
}

#[test]
fn las_zonas_inmunes_se_guardan_en_el_proyecto() {
    use livevt2d::model::Physics;
    use livevt2d::math::v2;
    let mut m = livevt2d::model::Model::default();
    let id = m.add("pelo", false);
    let mut ph = Physics::default();
    ph.points.push((v2(1.0, 2.0), v2(3.0, 4.0)));
    ph.frozen.push((v2(5.0, 6.0), 7.0));
    m.get_mut(id).unwrap().physics = Some(ph);
    let text = livevt2d::project::save(&m, &[]);
    let (back, _) = livevt2d::project::load(&text).unwrap();
    let got = back.get(id).unwrap().physics.clone().unwrap();
    assert_eq!(got.frozen, vec![(v2(5.0, 6.0), 7.0)]);
    assert_eq!(got.points.len(), 1);
}

#[test]
fn la_segmentacion_separa_por_color_y_respeta_el_fondo() {
    use livevt2d::magic::{self, Params};
    // 30x10: fondo blanco, un rectángulo rojo y uno azul.
    let (w, h) = (30usize, 10usize);
    let mut img = vec![255u8; w * h * 4];
    for y in 2..8 {
        for x in 3..12 {
            img[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&[220, 20, 20, 255]);
        }
        for x in 16..27 {
            img[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&[20, 20, 220, 255]);
        }
    }
    let p = Params { tolerance: 40, edge: 300, contiguous: true };
    let bg = magic::background(&img, w, h, &p);
    let (labels, n) = magic::segment(&img, w, h, &p, 4, 24, &bg);
    assert_eq!(n, 2, "dos piezas sin fondo");
    assert!(labels.iter().zip(&bg).all(|(&l, &b)| (l == 0) == b));
    let (_, all) = magic::segment(&img, w, h, &p, 4, 24, &vec![false; w * h]);
    assert_eq!(all, 3, "con el fondo son tres");
    // El límite de regiones une las más pequeñas.
    let (_, capped) = magic::segment(&img, w, h, &p, 1, 2, &bg);
    assert_eq!(capped, 2);
    let (_, one) = magic::segment(&img, w, h, &p, 1, 1, &bg);
    assert_eq!(one, 2, "sin vecinas que tocar no se pueden unir");
}

#[test]
fn las_zonas_inmunes_dibujadas_a_mano_funcionan_y_se_guardan() {
    use livevt2d::math::v2;
    use livevt2d::model::{Model, Physics};
    let poly = vec![v2(0.0, 0.0), v2(40.0, 0.0), v2(40.0, 40.0), v2(0.0, 40.0)];
    assert_eq!(livevt2d::sim::immunity_poly(v2(20.0, 20.0), &[poly.clone()]), 0.0);
    assert_eq!(livevt2d::sim::immunity_poly(v2(500.0, 500.0), &[poly.clone()]), 1.0);
    let edge = livevt2d::sim::immunity_poly(v2(45.0, 20.0), &[poly.clone()]);
    assert!(edge > 0.0 && edge < 1.0);
    let mut m = Model::default();
    let id = m.add("pelo", false);
    let mut ph = Physics::default();
    ph.points.push((v2(1.0, 2.0), v2(3.0, 4.0)));
    ph.frozen_poly.push(poly.clone());
    m.get_mut(id).unwrap().physics = Some(ph);
    let (back, _) = livevt2d::project::load(&livevt2d::project::save(&m, &[])).unwrap();
    assert_eq!(back.get(id).unwrap().physics.clone().unwrap().frozen_poly, vec![poly]);
}

#[test]
fn la_cadena_facial_se_guarda_en_el_proyecto() {
    use livevt2d::math::v2;
    let mut m = livevt2d::model::Model::default();
    let id = m.add("ojo", false);
    {
        let l = m.get_mut(id).unwrap();
        l.rest = vec![v2(0.0, 0.0), v2(10.0, 0.0), v2(20.0, 0.0)];
        l.pose = l.rest.clone();
        l.chain_face = true;
        l.chain_drive = vec![(0, v2(0.0, 0.0)), (3, v2(10.0, 8.0)), (0, v2(0.0, 0.0))];
    }
    let (back, _) = livevt2d::project::load(&livevt2d::project::save(&m, &[])).unwrap();
    let l = back.get(id).unwrap();
    assert!(l.chain_face);
    assert_eq!(l.chain_drive, vec![(0, v2(0.0, 0.0)), (3, v2(10.0, 8.0)), (0, v2(0.0, 0.0))]);
}

#[test]
fn el_lineart_detecta_lineas_y_las_traza_a_svg() {
    use livevt2d::lineart::{self, Adjust, Detect};
    // Hoja blanca 40x20 con una línea gris oscura horizontal de 2 px y un punto suelto.
    let (w, h) = (40usize, 20usize);
    let mut rgba = vec![255u8; w * h * 4];
    for x in 5..35 {
        for y in 9..11 {
            rgba[(y * w + x) * 4..(y * w + x) * 4 + 3].copy_from_slice(&[40, 40, 40]);
        }
    }
    rgba[(2 * w + 2) * 4..(2 * w + 2) * 4 + 3].copy_from_slice(&[40, 40, 40]);
    let gray = lineart::gray(&rgba, &Adjust::default());
    let d = Detect { min_area: 4, ..Detect::default() };
    let mask = lineart::auto_mask(&gray, w, h, &d);
    assert!(mask[9 * w + 20] && mask[10 * w + 20], "la línea se detecta");
    assert!(!mask[2 * w + 2], "el punto suelto se descarta");
    assert!(!mask[0], "el papel no es línea");
    // Correcciones a mano.
    let none = vec![false; w * h];
    let mut sub = none.clone();
    sub[9 * w + 20] = true;
    let mut add = none.clone();
    add[0] = true;
    let fin = lineart::combine(&mask, &add, &sub);
    assert!(!fin[9 * w + 20] && fin[0]);
    // Más grosor.
    let fat = lineart::grow(&mask, w, h, 1);
    assert!(fat[8 * w + 20] && !mask[8 * w + 20]);
    // Trazado: un anillo da dos bucles (fuera y hueco).
    let mut ring = vec![false; 25];
    for y in 0..5 {
        for x in 0..5 {
            ring[y * 5 + x] = !(x == 2 && y == 2);
        }
    }
    assert_eq!(lineart::trace(&ring, 5, 5, 0.0).len(), 2);
    let svg = lineart::to_svg(&mask, w, h, [0, 0, 0], 0.5);
    assert!(svg.contains("evenodd") && svg.contains("M"));
    // Imagen final con fondo transparente.
    let img = lineart::render(&mask, w, h, [0, 0, 0]);
    assert_eq!(img[(9 * w + 20) * 4 + 3], 255);
    assert_eq!(img[3], 0);
}

#[test]
fn el_lector_de_svg_dibuja_formas_y_capas() {
    use livevt2d::svg;
    let src = r##"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="100" height="50" viewBox="0 0 100 50">
 <defs><linearGradient id="g"/></defs>
 <g inkscape:label="Fondo"><rect x="0" y="0" width="50" height="50" fill="#ff0000"/></g>
 <g inkscape:label="Linea" transform="translate(50,0)"><path d="M 0 0 H 50 V 50 H 0 Z" style="fill:none;stroke:#0000ff;stroke-width:4"/>
 <circle cx="25" cy="25" r="10" fill="lime"/></g>
</svg>"##;
    let doc = svg::parse(src).expect("svg válido");
    assert_eq!((doc.w, doc.h), (100.0, 50.0));
    assert_eq!(doc.layer_names, vec!["Fondo".to_string(), "Linea".to_string()]);
    assert_eq!(svg::layer_count(&doc), 2);
    let img = svg::render(&doc, 100, 50, None);
    let px = |x: usize, y: usize| &img[(y * 100 + x) * 4..(y * 100 + x) * 4 + 4];
    assert_eq!(px(10, 25), &[255, 0, 0, 255], "rect rojo");
    assert_eq!(px(75, 25), &[0, 255, 0, 255], "círculo verde");
    assert_eq!(px(51, 25)[2], 255, "borde azul");
    assert_eq!(px(70, 5)[3], 0, "interior vacío (fill none)");
    let solo = svg::render(&doc, 100, 50, Some(0));
    assert_eq!(solo[(25 * 100 + 75) * 4 + 3], 0, "la capa 0 no incluye el círculo");
    // Arcos y curvas dan puntos.
    let arc = svg::path_points("M10 10 a5 5 0 0 1 10 0 q5 5 10 0 c1 1 2 2 3 3");
    assert!(arc[0].0.len() > 10);
    assert!(svg::parse("<html/>").is_none());
}

#[test]
fn los_contornos_se_guardan_y_se_leen() {
    use livevt2d::model::{Model, Outline};
    use livevt2d::project;
    let mut m = Model::default();
    m.add("a", false);
    m.outlines.push(Outline { on: true, width: 4.0, color: [0, 0, 0], alpha: 1.0, dx: 0.0, dy: 0.0 });
    m.outlines.push(Outline { on: false, width: 16.5, color: [255, 255, 255], alpha: 0.5, dx: 3.0, dy: -2.0 });
    let text = project::save(&m, &[]);
    let (back, _) = project::load(&text).expect("se lee");
    assert_eq!(back.outlines, m.outlines);
}

#[test]
fn el_lineart_quita_manchas_parecidas_a_una_muestra() {
    use livevt2d::lineart;
    let (w, h) = (30usize, 10usize);
    let mut rgba = vec![255u8; w * h * 4];
    let paint = |rgba: &mut Vec<u8>, x: usize, y: usize, c: [u8; 3]| rgba[(y * w + x) * 4..(y * w + x) * 4 + 3].copy_from_slice(&c);
    // Línea negra, y dos manchas marrones de 3x3.
    for x in 0..30 {
        paint(&mut rgba, x, 8, [20, 20, 20]);
    }
    for (cx, cy) in [(5usize, 3usize), (20, 3)] {
        for dy in 0..3 {
            for dx in 0..3 {
                paint(&mut rgba, cx + dx, cy + dy, [120, 80, 50]);
            }
        }
    }
    let mask: Vec<bool> = rgba.chunks_exact(4).map(|p| p[0] < 200).collect();
    let mut sample = vec![false; w * h];
    sample[4 * w + 6] = true; // un píxel de la primera mancha
    let out = lineart::like_sample(&rgba, w, h, &mask, &sample, 30, true, 0);
    assert!(out[3 * w + 5] && out[5 * w + 7], "mancha de la muestra entera");
    assert!(out[3 * w + 20], "la otra mancha, parecida");
    assert!(!out[8 * w + 10], "la línea negra no se toca");
    // Con tolerancia mínima y sin zonas enteras solo cae la muestra y lo idéntico.
    let few = lineart::like_sample(&rgba, w, h, &mask, &sample, 0, false, 0);
    assert!(few[4 * w + 6] && !out.is_empty());
    // Mapa de contraste: la línea oscura destaca.
    let gray = lineart::gray(&rgba, &lineart::Adjust::default());
    let c = lineart::contrast_map(&gray, w, h, 6, 0.95);
    assert!(c[8 * w + 10] > 0.3 && c[0] < 0.0);
}
