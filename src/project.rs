//! Guardado del modelo en texto (.livevt). Las imágenes se referencian por ruta.
use crate::trf;
use crate::math::{v2, V2};
use crate::rig::{Bone, BoneKind};
use crate::model::{Expression, Layer, Mask, Model, MouthShape, Physics, Pose, Role, Side, SourceRef, Tuning};

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}
fn opt<T: ToString>(o: Option<T>) -> String {
    o.map(|v| v.to_string()).unwrap_or_else(|| "-".into())
}
fn points(p: &[V2]) -> String {
    p.iter().map(|p| format!("{},{}", p.x, p.y)).collect::<Vec<_>>().join(";")
}

fn mask_text(mask: &Option<Mask>) -> String {
    match mask {
        None => "-".into(),
        Some(Mask::Layer(id)) => format!("l:{id}"),
        Some(Mask::File(i)) => format!("f:{i}"),
        Some(Mask::Draw(polys)) => format!("d:{}", polys.iter().map(|p| points(p)).collect::<Vec<_>>().join("|")),
    }
}

fn parse_mask(s: &str) -> Result<Option<Mask>, String> {
    Ok(match s.split_once(':') {
        None => None,
        Some(("l", id)) => Some(Mask::Layer(num(id)?)),
        Some(("f", i)) => Some(Mask::File(num(i)?)),
        Some(("d", polys)) => Some(Mask::Draw(
            polys.split('|').filter(|p| !p.is_empty()).map(parse_points).collect::<Result<_, _>>()?,
        )),
        _ => return Err("máscara inválida".into()),
    })
}

fn parse_shapes(s: &str) -> Result<Vec<MouthShape>, String> {
    s.split('|')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut f = p.splitn(3, ':');
            let (Some(kind), Some(image), Some(warp)) = (f.next(), f.next(), f.next()) else {
                return Err("forma de boca inválida".into());
            };
            Ok(MouthShape { kind: num(kind)?, image: maybe(image)?, warp: parse_points(warp)? })
        })
        .collect()
}

pub fn save(model: &Model, sources: &[SourceRef]) -> String {
    let mut s = String::from("livevt2d\t18\n");
    for src in sources {
        s += &format!("img\t{}\t{}\n", opt(src.psd_layer), clean(&src.path));
    }
    for l in &model.layers {
        let ph = l.physics.as_ref().map(|p| {
            let mut s = format!("{},{},{},{},{},{}", p.stiffness, p.damping, p.gravity, p.speed, p.inertia, p.wind);
            for (a, t) in &p.points {
                s += &format!("|{},{},{},{}", a.x, a.y, t.x, t.y);
            }
            for (c, r) in &p.frozen {
                s += &format!("|F:{},{},{}", c.x, c.y, r);
            }
            for poly in &p.frozen_poly {
                let pts: Vec<String> = poly.iter().map(|q| format!("{},{}", q.x, q.y)).collect();
                s += &format!("|P:{}", pts.join(";"));
            }
            s
        });
        let f = [
            "layer".to_string(), l.id.to_string(), clean(&l.name), (l.is_group as u8).to_string(),
            opt(l.group), opt(l.parent), (l.visible as u8).to_string(), l.opacity.to_string(),
            opt(l.images[0]), opt(l.images[1]), l.pos.x.to_string(), l.pos.y.to_string(),
            l.pivot.x.to_string(), l.pivot.y.to_string(), l.rot.to_string(), l.scale.to_string(),
            points(&l.rest), points(&l.pose), opt(ph),
            points(&l.clip), opt(l.zone_of), (l.cut as u8).to_string(),
            Role::ALL.iter().position(|&r| r == l.role).unwrap_or(0).to_string(), l.range.to_string(),
            Side::ALL.iter().position(|&x| x == l.side).unwrap_or(2).to_string(),
            (l.flip_x as u8).to_string(), (l.flip_y as u8).to_string(), points(&l.warp),
            (l.jaw_follow as u8).to_string(),
            opt(l.safe.map(|(c, r, a)| format!("{},{},{},{},{a}", c.x, c.y, r.x, r.y))),
            mask_text(&l.mask), (l.mask_invert as u8).to_string(),
            l.shapes.iter().map(|s| format!("{}:{}:{}", s.kind, opt(s.image), points(&s.warp))).collect::<Vec<_>>().join("|"),
            points(&l.jaw_area),
            l.stretch.x.to_string(), l.stretch.y.to_string(),
            (l.chain_phys as u8).to_string(), l.chain_reach.to_string(), (l.is_mask as u8).to_string(),
            l.grid[0].to_string(), l.grid[1].to_string(),
            l.tint[0].to_string(), l.tint[1].to_string(), l.tint[2].to_string(),
            l.colorize.to_string(), l.color[0].to_string(), l.color[1].to_string(), l.color[2].to_string(),
            (l.chain_face as u8).to_string(),
            l.chain_drive.iter().map(|(c, t)| format!("{c},{},{}", t.x, t.y)).collect::<Vec<_>>().join(";"),
        ];
        s += &f.join("\t");
        s.push('\n');
    }
    let poses = |s: &mut String, list: &[(u32, Pose)]| {
        for (id, p) in list {
            let visible = opt(p.visible.map(|v| v as u8));
            *s += &format!(
                "pose\t{id}\t{}\t{}\t{}\t{}\t{visible}\t{}\t{}\t{}\n",
                p.pos.x, p.pos.y, p.rot, p.scale, points(&p.warp), p.stretch.x, p.stretch.y
            );
        }
    };
    for e in &model.expressions {
        s += &format!("expr\t{}\t{}\t{}\n", clean(&e.name), e.key, e.mods);
        poses(&mut s, &e.poses);
        for (root, k) in &e.variants {
            s += &format!("variant\t{root}\t{k}\n");
        }
    }
    if !model.folded.0.is_empty() {
        s += &format!("fold\t{}\n", model.folded.0.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(";"));
    }
    s += "turn\n";
    poses(&mut s, &model.turn.poses);
    if !model.prepared.is_empty() {
        s += &format!("prep\t{}\n", model.prepared.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(";"));
    }
    for v in &model.variations {
        s += &format!("var\t{}\t{}\t{}\t{}\n", v.root, clean(&v.expr.name), v.function.code(), v.kind.code());
        poses(&mut s, &v.expr.poses);
    }
    for l in &model.layers {
        if let Some(e) = &l.erased {
            s += &format!("erase\t{}\t{}\t{}\t{}\n", l.id, e.w, e.h, e.text());
        }
    }
    for p in &model.params {
        s += &format!("param\t{}\t{}\t{}\n", p.root, p.channel.code(), p.invert as u8);
    }
    for (root, k) in &model.var_active {
        s += &format!("varsel\t{root}\t{k}\n");
    }
    if model.tune != Tuning::default() {
        let t = &model.tune;
        s += &format!(
            "tune\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            t.neck, t.torso, t.acc_neck, t.acc_body, t.nod, t.smile,
            t.part.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(";")
        );
    }
    if model.flat != 0.0 || model.anchor != 0.0 {
        s += &format!("depth\t{}\t{}\n", model.flat, model.anchor);
    }
    for o in &model.outlines {
        s += &format!("outline\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n", o.on as u8, o.width, o.color[0], o.color[1], o.color[2], o.alpha, o.dx, o.dy);
    }
    if !model.no_bones.is_empty() {
        s += &format!("nobones\t{}\n", model.no_bones.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(";"));
    }
    for (pupil, up, low) in &model.lids {
        s += &format!("lids\t{pupil}\t{}\t{}\n", opt(*up), opt(*low));
    }
    for b in &model.bones {
        let kind = BoneKind::ALL.iter().position(|&k| k == b.kind).unwrap_or(3);
        let ids = b.layers.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(";");
        let parent = b.parent.map_or(-1, |p| p as i64);
        s += &format!(
            "bone\t{}\t{kind}\t{}\t{}\t{}\t{}\t{ids}\t{parent}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            clean(&b.name), b.joint.x, b.joint.y, b.tip.x, b.tip.y, b.color, b.channel, b.reach,
            points(&b.points),
            b.marks.iter().map(|m| m.to_string()).collect::<Vec<_>>().join(";"),
            b.scale
        );
    }
    s
}

fn num<T: std::str::FromStr>(s: &str) -> Result<T, String> {
    s.parse().map_err(|_| trf!("valor inválido: {}", s))
}
fn maybe<T: std::str::FromStr>(s: &str) -> Result<Option<T>, String> {
    if s == "-" { Ok(None) } else { num(s).map(Some) }
}
fn parse_points(s: &str) -> Result<Vec<V2>, String> {
    s.split(';')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (x, y) = p.split_once(',').ok_or("punto inválido")?;
            Ok(v2(num(x)?, num(y)?))
        })
        .collect()
}

fn parse_physics(text: &str, version: u8, rest: &mut Vec<V2>, pose: &mut Vec<V2>) -> Result<Physics, String> {
    let mut groups = text.split('|');
    let v: Vec<f32> = groups.next().unwrap_or("").split(',').map(num).collect::<Result<_, _>>()?;
    let expected = match version {
        1 => 4,
        2 => 8,
        3 | 4 => 5,
        _ => 6,
    };
    if v.len() != expected {
        return Err("físicas inválidas".into());
    }
    let mut p = Physics { stiffness: v[0], damping: v[1], gravity: v[2], speed: v[3], ..Physics::default() };
    match version {
        1 => {
            // En la versión 1 las físicas usaban la cadena.
            if rest.len() > 1 {
                p.points.push((rest[0], rest[rest.len() - 1]));
                rest.clear();
                pose.clear();
            }
        }
        2 => p.points.push((v2(v[4], v[5]), v2(v[6], v[7]))),
        _ => {
            p.inertia = v[4];
            p.wind = v.get(5).copied().unwrap_or(0.0);
            for g in groups {
                if let Some(z) = g.strip_prefix("P:") {
                    let mut poly = Vec::new();
                    for pair in z.split(';') {
                        let q: Vec<f32> = pair.split(',').map(num).collect::<Result<_, _>>()?;
                        if q.len() != 2 {
                            return Err("zona inmune inválida".into());
                        }
                        poly.push(v2(q[0], q[1]));
                    }
                    p.frozen_poly.push(poly);
                    continue;
                }
                if let Some(z) = g.strip_prefix("F:") {
                    let q: Vec<f32> = z.split(',').map(num).collect::<Result<_, _>>()?;
                    if q.len() != 3 {
                        return Err("zona inmune inválida".into());
                    }
                    p.frozen.push((v2(q[0], q[1]), q[2]));
                    continue;
                }
                let q: Vec<f32> = g.split(',').map(num).collect::<Result<_, _>>()?;
                if q.len() != 4 {
                    return Err("punto de físicas inválido".into());
                }
                p.points.push((v2(q[0], q[1]), v2(q[2], q[3])));
            }
        }
    }
    Ok(p)
}

pub fn load(text: &str) -> Result<(Model, Vec<SourceRef>), String> {
    let mut lines = text.lines();
    let version = match lines.next() {
        Some("titere\t1") => 1,
        Some("titere\t2") => 2,
        Some("livevt2d\t3") => 3,
        Some("livevt2d\t4") => 4,
        Some("livevt2d\t5") => 5,
        Some("livevt2d\t6") => 6,
        Some("livevt2d\t7") => 7,
        Some("livevt2d\t8") => 8,
        Some("livevt2d\t9") => 9,
        Some("livevt2d\t10") => 10,
        Some("livevt2d\t11") => 11,
        Some("livevt2d\t12") => 12,
        Some("livevt2d\t13") => 13,
        Some("livevt2d\t14") => 14,
        Some("livevt2d\t15") => 15,
        Some("livevt2d\t16") => 16,
        Some("livevt2d\t17") => 17,
        Some("livevt2d\t18") => 18,
        _ => return Err("no es un proyecto de LiveVT2d".into()),
    };
    let mut model = Model::default();
    let mut sources = Vec::new();
    let mut mode = 0u8; // 0 expresión, 1 giro, 2 variación
    for line in lines {
        let f: Vec<&str> = line.split('\t').collect();
        match f.as_slice() {
            ["img", psd, path] => sources.push(SourceRef { path: path.to_string(), psd_layer: maybe(psd)? }),
            ["layer", id, name, grp, group, parent, vis, op, i0, i1, px, py, vx, vy, rot, scale, rest, pose, ph, extra @ ..]
                if extra.len() == match version {
                    1 => 0,
                    2 | 3 => 3,
                    4 => 5,
                    5 => 6,
                    6 => 9,
                    7 => 14,
                    8 => 15,
                    9 | 10 => 17,
                    11 => 20,
                    12..=17 => 29,
                    _ => 31,
                } =>
            {
                let mut rest = parse_points(rest)?;
                let mut pose = parse_points(pose)?;
                let role = match extra.get(3) {
                    Some(r) => Role::ALL.get(num::<usize>(r)?).copied().unwrap_or_default(),
                    None => Role::None,
                };
                // Antes de la 5 el recorrido era en píxeles y no había lados.
                let (range, side) = match extra {
                    [_, _, _, _, range, side, ..] => (num(range)?, Side::ALL.get(num::<usize>(side)?).copied().unwrap_or_default()),
                    _ => (0.0, Side::Both),
                };
                let (clip, zone_of, cut) = match extra {
                    [clip, zone_of, cut, ..] => (parse_points(clip)?, maybe(zone_of)?, *cut == "1"),
                    _ => (Vec::new(), None, false),
                };
                let physics = if *ph == "-" {
                    None
                } else {
                    Some(parse_physics(ph, version, &mut rest, &mut pose)?)
                };
                let layer = Layer {
                    id: num(id)?,
                    name: name.to_string(),
                    is_group: *grp == "1",
                    group: maybe(group)?,
                    parent: maybe(parent)?,
                    visible: *vis == "1",
                    opacity: num(op)?,
                    images: [maybe(i0)?, maybe(i1)?],
                    pos: v2(num(px)?, num(py)?),
                    pivot: v2(num(vx)?, num(vy)?),
                    rot: num(rot)?,
                    scale: num(scale)?,
                    stretch: match (extra.get(15), extra.get(16)) {
                        (Some(x), Some(y)) => v2(num(x)?, num(y)?),
                        _ => v2(1.0, 1.0),
                    },
                    rest,
                    pose,
                    physics,
                    clip,
                    zone_of,
                    cut,
                    role,
                    side,
                    range,
                    flip_x: extra.get(6) == Some(&"1"),
                    flip_y: extra.get(7) == Some(&"1"),
                    warp: match extra.get(8) {
                        Some(w) => parse_points(w)?,
                        None => Vec::new(),
                    },
                    jaw_follow: extra.get(9) == Some(&"1"),
                    safe: match extra.get(10) {
                        Some(&t) if t != "-" => {
                            let v: Vec<f32> = t.split(',').map(num).collect::<Result<_, _>>()?;
                            if v.len() != 4 && v.len() != 5 {
                                return Err("zona de pupila inválida".into());
                            }
                            Some((v2(v[0], v[1]), v2(v[2], v[3]), v.get(4).copied().unwrap_or(0.0)))
                        }
                        _ => None,
                    },
                    mask: match extra.get(11) {
                        Some(t) => parse_mask(t)?,
                        None => None,
                    },
                    mask_invert: extra.get(12) == Some(&"1"),
                    jaw_area: match extra.get(14) {
                        Some(t) => parse_points(t)?,
                        None => Vec::new(),
                    },
                    chain_phys: extra.get(17) == Some(&"1"),
                    chain_face: extra.get(29) == Some(&"1"),
                    chain_drive: match extra.get(30) {
                        Some(t) if !t.is_empty() => {
                            let mut out = Vec::new();
                            for item in t.split(';') {
                                let q: Vec<&str> = item.split(',').collect();
                                if q.len() != 3 {
                                    return Err("cadena facial inválida".into());
                                }
                                out.push((byte(q.first()), v2(num(q[1])?, num(q[2])?)));
                            }
                            out
                        }
                        _ => Vec::new(),
                    },
                    chain_reach: match extra.get(18) {
                        Some(r) => num(r)?,
                        None => 0.0,
                    },
                    is_mask: extra.get(19) == Some(&"1"),
                    erased: None,
                    grid: [byte(extra.get(20)), byte(extra.get(21))],
                    tint: if extra.len() > 24 { [byte(extra.get(22)), byte(extra.get(23)), byte(extra.get(24))] } else { [255, 255, 255] },
                    colorize: match extra.get(25) {
                        Some(c) => num(c)?,
                        None => 0.0,
                    },
                    color: if extra.len() > 28 { [byte(extra.get(26)), byte(extra.get(27)), byte(extra.get(28))] } else { [255, 120, 120] },
                    shapes: match extra.get(13) {
                        Some(t) => parse_shapes(t)?,
                        None => Vec::new(),
                    },
                };
                model.next_id = model.next_id.max(layer.id);
                model.layers.push(layer);
            }
            ["expr", name, key, mods] => model.expressions.push(Expression {
                name: name.to_string(),
                key: num(key)?,
                mods: num(mods)?,
                poses: Vec::new(),
                variants: Vec::new(),
            }),
            ["variant", root, k] => model.expressions.last_mut().ok_or("variante sin expresión")?.variants.push((num(root)?, num(k)?)),
            ["prep", ids] => model.prepared = ids.split(';').filter(|i| !i.is_empty()).map(num).collect::<Result<_, _>>()?,
            ["var", root, name @ ..] if matches!(name.len(), 1..=3) => {
                mode = 2;
                let mut v = crate::model::Variation { root: num(root)?, ..Default::default() };
                v.expr.name = name[0].to_string();
                v.function = crate::model::VarUse::from_code(name.get(1).and_then(|c| c.parse().ok()).unwrap_or(0));
                v.kind = crate::model::VarKind::from_code(name.get(2).and_then(|c| c.parse().ok()).unwrap_or(0));
                model.variations.push(v);
            }
            ["param", root, channel, invert] => model.params.push(crate::model::Param {
                root: num(root)?,
                channel: crate::tracking::Channel::from_code(num(channel)?),
                invert: *invert == "1",
            }),
            ["erase", id, w, h, runs] => {
                let id: u32 = num(id)?;
                let erased = crate::magic::Erased::parse(num(w)?, num(h)?, runs).ok_or("borrado inválido")?;
                if let Some(l) = model.get_mut(id) {
                    l.erased = Some(erased);
                }
            }
            ["varsel", root, k] => model.var_active.push((num(root)?, num(k)?)),
            ["pose", id, x, y, rot, scale, visible, warp, stretch @ ..] if stretch.len() == 0 || stretch.len() == 2 => {
                let pose = Pose {
                    pos: v2(num(x)?, num(y)?),
                    rot: num(rot)?,
                    scale: num(scale)?,
                    stretch: match stretch {
                        [x, y] => v2(num(x)?, num(y)?),
                        _ => v2(1.0, 1.0),
                    },
                    visible: maybe::<u8>(visible)?.map(|v| v == 1),
                    warp: parse_points(warp)?,
                };
                let expression = match mode {
                    1 => &mut model.turn,
                    2 => &mut model.variations.last_mut().ok_or("pose sin variación")?.expr,
                    _ => model.expressions.last_mut().ok_or("pose sin expresión")?,
                };
                expression.poses.push((num(id)?, pose));
            }
            ["turn"] => mode = 1,
            ["fold", ids] => model.folded.0 = ids.split(';').map(num).collect::<Result<_, _>>()?,
            ["lids", pupil, up, low] => model.lids.push((num(pupil)?, maybe(up)?, maybe(low)?)),
            ["tune", neck, torso, acc_neck, acc_body, nod, smile, part] => {
                let f = |v: &str| v.parse::<f32>().map_err(|_| format!("valor inválido: {v}"));
                let mut tune = Tuning { neck: f(neck)?, torso: f(torso)?, acc_neck: f(acc_neck)?, acc_body: f(acc_body)?, nod: f(nod)?, smile: f(smile)?, part: [1.0; 6] };
                for (slot, v) in tune.part.iter_mut().zip(part.split(';')) {
                    *slot = f(v)?;
                }
                model.tune = tune;
            }
            ["depth", flat, anchor] => {
                model.flat = flat.parse().map_err(|_| format!("valor inválido: {flat}"))?;
                model.anchor = anchor.parse().map_err(|_| format!("valor inválido: {anchor}"))?;
            }
            ["outline", on, width, r, g, b, alpha, dx, dy] => {
                let f = |v: &str| v.parse::<f32>().map_err(|_| format!("valor inválido: {v}"));
                let c = |v: &str| v.parse::<u8>().map_err(|_| format!("valor inválido: {v}"));
                model.outlines.push(livevt2d_outline(*on == "1", f(width)?, [c(r)?, c(g)?, c(b)?], f(alpha)?, f(dx)?, f(dy)?));
            }
            ["nobones", ids] => model.no_bones = ids.split(';').filter(|i| !i.is_empty()).map(num).collect::<Result<_, _>>()?,
            ["bone", name, kind, jx, jy, tx, ty, ids, extra @ ..] if extra.len() <= 7 => model.bones.push(Bone {
                points: parse_points(extra.get(4).copied().unwrap_or(""))?,
                marks: extra.get(5).map_or(Ok(Vec::new()), |m| m.split(';').filter(|i| !i.is_empty()).map(num).collect::<Result<Vec<u16>, _>>())?,
                scale: extra.get(6).and_then(|c| c.parse().ok()).unwrap_or(0.0),
                channel: extra.get(2).and_then(|c| c.parse().ok()).unwrap_or(0),
                reach: extra.get(3).and_then(|c| c.parse().ok()).unwrap_or(0.0),
                parent: extra.first().and_then(|p| p.parse::<i64>().ok()).filter(|&p| p >= 0).map(|p| p as usize),
                color: extra.get(1).and_then(|c| c.parse().ok()).unwrap_or(0),
                name: name.to_string(),
                kind: BoneKind::ALL.get(num::<usize>(kind)?).copied().unwrap_or(BoneKind::Free),
                joint: v2(num(jx)?, num(jy)?),
                tip: v2(num(tx)?, num(ty)?),
                layers: ids.split(';').filter(|i| !i.is_empty()).map(num).collect::<Result<_, _>>()?,
            }),
            [""] => {}
            _ => return Err("línea inválida en el proyecto".into()),
        }
    }
    Ok((model, sources))
}

fn byte(s: Option<&&str>) -> u8 {
    s.and_then(|t| t.parse().ok()).unwrap_or(0)
}

fn livevt2d_outline(on: bool, width: f32, color: [u8; 3], alpha: f32, dx: f32, dy: f32) -> crate::model::Outline {
    crate::model::Outline { on, width, color, alpha, dx, dy }
}
