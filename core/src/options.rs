//! Minecraft's options.txt in the form another version of it reads. The steps are the ones Minecraft takes itself when it
//! updates, and here they also go back. Versions are the number in the file's "version:" line.
pub const NAMED_KEYS: i32 = 1344;
/// Keys by the number they had before 1.13.
const KEYS: &[(i32, &str)] = &[
    (11, "0"), (2, "1"), (3, "2"), (4, "3"), (5, "4"), (6, "5"), (7, "6"), (8, "7"), (9, "8"), (10, "9"), (30, "a"), (40, "apostrophe"), (48, "b"), (43, "backslash"),
    (14, "backspace"), (46, "c"), (58, "caps.lock"), (51, "comma"), (32, "d"), (211, "delete"), (208, "down"), (18, "e"), (207, "end"), (28, "enter"), (13, "equal"), (1, "escape"),
    (33, "f"), (59, "f1"), (68, "f10"), (87, "f11"), (88, "f12"), (100, "f13"), (101, "f14"), (102, "f15"), (103, "f16"), (104, "f17"), (105, "f18"), (113, "f19"), (60, "f2"),
    (61, "f3"), (62, "f4"), (63, "f5"), (64, "f6"), (65, "f7"), (66, "f8"), (67, "f9"), (34, "g"), (41, "grave.accent"), (35, "h"), (199, "home"), (23, "i"), (210, "insert"),
    (36, "j"), (37, "k"), (82, "keypad.0"), (79, "keypad.1"), (80, "keypad.2"), (81, "keypad.3"), (75, "keypad.4"), (76, "keypad.5"), (77, "keypad.6"), (71, "keypad.7"),
    (72, "keypad.8"), (73, "keypad.9"), (78, "keypad.add"), (83, "keypad.decimal"), (181, "keypad.divide"), (156, "keypad.enter"), (141, "keypad.equal"), (55, "keypad.multiply"),
    (74, "keypad.subtract"), (38, "l"), (203, "left"), (56, "left.alt"), (26, "left.bracket"), (29, "left.control"), (42, "left.shift"), (219, "left.win"), (50, "m"),
    (12, "minus"), (49, "n"), (69, "num.lock"), (24, "o"), (25, "p"), (209, "page.down"), (201, "page.up"), (197, "pause"), (52, "period"), (183, "print.screen"), (16, "q"),
    (19, "r"), (205, "right"), (184, "right.alt"), (27, "right.bracket"), (157, "right.control"), (54, "right.shift"), (220, "right.win"), (31, "s"), (70, "scroll.lock"),
    (39, "semicolon"), (53, "slash"), (57, "space"), (20, "t"), (15, "tab"), (22, "u"), (200, "up"), (47, "v"), (17, "w"), (45, "x"), (21, "y"), (44, "z"),
];
/// What the one graphics setting was split into: fast, fancy, fabulous.
const GRAPHICS: [(&str, [&str; 3]); 4] = [("cutoutLeaves", ["false", "true", "true"]), ("weatherRadius", ["5", "10", "10"]), ("vignette", ["false", "true", "true"]), ("improvedTransparency", ["false", "false", "true"])];

/// Keys that changed their name, and since when.
const NAMES: [([&str; 2], i32); 2] = [(["key_key.swapHands", "key_key.swapOffhand"], 2558), (["key_key.socialInteractions", "key_key.otherPlayers"], 5121)];

/// Whether this is the name a renamed key does not have in that version.
pub fn other_name(key: &str, version: i32) -> bool {
    NAMES.iter().any(|(pair, at)| pair[usize::from(version < *at)] == key)
}

type Lines = Vec<(String, String)>;

/// The number of a released version, near enough to know which form it reads.
pub fn number(mc: &str) -> Option<i32> {
    let v = mc.split('.').map(|p| p.parse::<i32>().ok()).collect::<Option<Vec<_>>>()?;
    let at = |n: usize| v.get(n).copied().unwrap_or(0);
    Some(match (at(0), at(1), at(2)) {
        (1, ..=8, _) => 0,
        (1, 9 | 10, _) => 512,
        (1, 11 | 12, _) => 1343,
        (1, 13, _) => 1519,
        (1, 14 | 15, _) => 1952,
        (1, 16..=18, _) => 2566,
        (1, 19, ..=2) => 3105,
        (1, 19, _) | (1, 20, ..=4) => 3218,
        (1, 20, _) => 3837,
        (1, 21, ..=10) => 3953,
        (1, _, _) => 4671,
        (_, ..=3, _) => 4700,
        _ => 5141,
    })
}

fn key(v: &str, from: i32, to: i32) -> Option<String> {
    if (from < NAMED_KEYS) == (to < NAMED_KEYS) {
        return Some(v.into());
    }
    if to >= NAMED_KEYS {
        let n: i32 = v.parse().ok()?;
        return match n {
            0 => Some("key.keyboard.unknown".into()),
            -100 => Some("key.mouse.left".into()),
            -99 => Some("key.mouse.right".into()),
            -98 => Some("key.mouse.middle".into()),
            -97..0 => Some(format!("key.mouse.{}", n + 101)),
            _ => KEYS.iter().find(|k| k.0 == n).map(|k| format!("key.keyboard.{}", k.1)),
        };
    }
    if let Some(m) = v.strip_prefix("key.mouse.") {
        let n = match m { "left" => -100, "right" => -99, "middle" => -98, m => m.parse::<i32>().ok()? - 101 };
        return Some(n.to_string());
    }
    let name = v.strip_prefix("key.keyboard.")?;
    (name == "unknown").then_some(0).or_else(|| KEYS.iter().find(|k| k.1 == name).map(|k| k.0)).map(|n| n.to_string())
}

/// What the other version has no word for is left out, so it keeps its own.
pub fn convert(lines: Lines, from: i32, to: i32) -> Lines {
    let crossed = |at: i32| (from < at) != (to < at);
    let mut out: Lines = vec![];
    let get = |k: &str| lines.iter().find(|l| l.0 == k).map(|l| l.1.trim_matches('"'));
    // 0 fast, 1 fancy, 2 fabulous
    let level = get("graphicsMode").and_then(|v| v.parse::<usize>().ok()).filter(|n| *n < 3)
        .or_else(|| match get("graphicsPreset")? { "fast" => Some(0), "fancy" => Some(1), "fabulous" => Some(2), _ => None })
        .or_else(|| get("fancyGraphics").map(|v| usize::from(v == "true")))
        .or_else(|| get("cutoutLeaves").map(|v| if get("improvedTransparency") == Some("true") { 2 } else { usize::from(v == "true") }));
    for (k, v) in &lines {
        if matches!(k.as_str(), "fancyGraphics" | "graphicsMode" | "graphicsPreset") && (crossed(2556) || crossed(4651)) {
            continue;
        }
        let v = match k.as_str() {
            k if k.starts_with("key_") => key(v, from, to),
            "ao" if crossed(3214) => Some(if to < 3214 { if v == "true" { "2" } else { "0" } } else if v == "0" { "false" } else { "true" }.into()),
            "menuBackgroundBlurriness" if crossed(3943) => v.parse::<f32>().ok().map(|n| if to < 3943 { format!("{}", n / 10.0) } else { format!("{}", (n * 10.0).round()) }),
            "lang" if crossed(816) => match v.split_once('_') {
                Some((a, b)) if to < 816 => Some(format!("{a}_{}", b.to_uppercase())),
                _ => Some(v.to_lowercase()),
            },
            // Older ones read these words as they stand.
            "renderClouds" if to < 3105 => Some(v.trim_matches('"').into()),
            _ => Some(v.clone()),
        };
        let Some(v) = v else { continue };
        // These only changed their name, and a name a version doesn't know does no harm: both are written.
        if let Some(pair) = NAMES.iter().find(|(p, at)| p.contains(&k.as_str()) && crossed(*at)).map(|p| p.0) {
            out.retain(|l| !pair.contains(&l.0.as_str()));
            out.extend(pair.map(|n| (n.to_string(), v.clone())));
        } else if !out.iter().any(|l| l.0 == *k) {
            out.push((k.clone(), v));
        }
    }
    if let Some(n) = level.filter(|_| crossed(2556) || crossed(4651)) {
        if to < 2556 {
            out.push(("fancyGraphics".into(), (n > 0).to_string()));
        } else if to < 4651 {
            out.push(("graphicsMode".into(), n.to_string()));
        } else {
            out.retain(|l| GRAPHICS.iter().all(|g| g.0 != l.0));
            out.extend(GRAPHICS.map(|(k, v)| (k.to_string(), v[n].to_string())));
            out.push(("graphicsPreset".into(), "\"custom\"".into()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(s: &str, from: &str, to: &str) -> String {
        let l = s.split(' ').map(|l| l.split_once(':').unwrap()).map(|(a, b)| (a.to_string(), b.to_string())).collect();
        convert(l, number(from).unwrap(), number(to).unwrap()).into_iter().map(|(a, b)| format!("{a}:{b}")).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn keys_go_both_ways() {
        let (old, new) = ("key_a:57 key_b:-100 key_c:-96 key_d:0 key_e:184", "key_a:key.keyboard.space key_b:key.mouse.left key_c:key.mouse.5 key_d:key.keyboard.unknown key_e:key.keyboard.right.alt");
        assert_eq!(go(old, "1.8.9", "26.4.1"), new);
        assert_eq!(go(new, "26.4.1", "1.12.2"), old);
        assert_eq!(go("key_a:key.keyboard.world.1", "1.20.1", "1.8.9"), "", "no such key there");
        for (n, k) in KEYS {
            assert_eq!(key(&n.to_string(), 0, 5000).and_then(|v| key(&v, 5000, 0)).as_deref(), Some(n.to_string().as_str()), "{k}");
        }
    }

    #[test]
    fn values_take_the_form_of_the_other_version() {
        assert_eq!(go("ao:2 fancyGraphics:true lang:en_US", "1.8.9", "1.20.1"), "ao:true lang:en_us graphicsMode:1");
        assert_eq!(go("ao:false graphicsPreset:\"fabulous\" renderClouds:\"fast\"", "26.4.1", "1.12.2"), "ao:0 renderClouds:fast fancyGraphics:true");
        assert_eq!(go("graphicsMode:0", "1.20.1", "1.21.11"), "cutoutLeaves:false weatherRadius:5 vignette:false improvedTransparency:false graphicsPreset:\"custom\"");
        assert_eq!(go("menuBackgroundBlurriness:5", "1.21.1", "1.20.6"), "menuBackgroundBlurriness:0.5");
        assert_eq!(go("key_key.socialInteractions:key.keyboard.p", "1.21.11", "26.4.1"), "key_key.socialInteractions:key.keyboard.p key_key.otherPlayers:key.keyboard.p");
        let same = "ao:true graphicsPreset:\"fancy\" renderClouds:\"true\" key_a:key.keyboard.a";
        assert_eq!(go(same, "1.21.11", "26.4.1"), same);
    }
}
