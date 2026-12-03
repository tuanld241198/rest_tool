//! Tab Params: tách query của URL thành các dòng tên/giá trị và ghép lại.
//!
//! URL là nguồn dữ liệu duy nhất (không lưu bản sao các param trong Editor): mỗi lần vẽ tab
//! thì tách ra, sửa xong thì ghép lại vào URL. Giữ nguyên văn bản (không giải mã %xx) để
//! `{{biến}}` và giá trị đã mã hoá đi vòng không đổi.

/// Một param trong query.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Param {
    pub name: String,
    pub value: String,
    /// Có dấu `=` (phân biệt `?flag` với `?flag=`).
    pub eq: bool,
}

/// Param đang bỏ tích: không nằm trong URL, nhớ vị trí trong danh sách để hiện đúng chỗ.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Off {
    pub pos: usize,
    pub param: Param,
}

/// Một dòng của tab Params.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Row {
    pub enabled: bool,
    pub param: Param,
}

/// Danh sách dòng: param bật (từ URL) xen param tắt theo vị trí đã nhớ.
pub fn rows(url: &str, off: &[Off]) -> Vec<Row> {
    let mut out: Vec<Row> = parse(url)
        .into_iter()
        .map(|param| Row {
            enabled: true,
            param,
        })
        .collect();
    // `off` luôn được ghi theo thứ tự vị trí tăng dần (xem `store`).
    for o in off {
        let at = o.pos.min(out.len());
        out.insert(
            at,
            Row {
                enabled: false,
                param: o.param.clone(),
            },
        );
    }
    out
}

/// Ghi lại các dòng: dòng bật vào query của URL, dòng tắt vào `off` (kèm vị trí).
pub fn store(url: &mut String, off: &mut Vec<Off>, rows: &[Row]) {
    off.clear();
    let mut on = Vec::with_capacity(rows.len());
    for (pos, r) in rows.iter().enumerate() {
        if r.enabled {
            on.push(r.param.clone());
        } else {
            off.push(Off {
                pos,
                param: r.param.clone(),
            });
        }
    }
    write(url, &on);
}

/// Vị trí query trong URL: (đầu `?`, cuối query = đầu `#` hoặc hết chuỗi).
fn bounds(url: &str) -> Option<(usize, usize)> {
    let end = url.find('#').unwrap_or(url.len());
    let q = url[..end].find('?')?;
    Some((q, end))
}

fn parts(url: &str) -> impl Iterator<Item = &str> {
    let q = bounds(url).map_or("", |(q, end)| &url[q + 1..end]);
    q.split('&').filter(|s| !s.is_empty())
}

/// Số param, không cấp phát (dùng cho nhãn tab mỗi khung hình).
pub fn count(url: &str) -> usize {
    parts(url).count()
}

/// Tách query của `url` thành các param.
pub fn parse(url: &str) -> Vec<Param> {
    parts(url)
        .map(|p| match p.split_once('=') {
            Some((n, v)) => Param {
                name: n.into(),
                value: v.into(),
                eq: true,
            },
            None => Param {
                name: p.into(),
                value: String::new(),
                eq: false,
            },
        })
        .collect()
}

/// Mã hoá ký tự sẽ làm vỡ cấu trúc query khi người dùng gõ vào ô.
fn push_escaped(out: &mut String, s: &str, name: bool) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("%26"),
            '#' => out.push_str("%23"),
            '=' if name => out.push_str("%3D"),
            _ => out.push(c),
        }
    }
}

/// Thay query của `url` bằng `params` (giữ phần trước `?` và `#fragment`).
pub fn write(url: &mut String, params: &[Param]) {
    let (base_end, frag_start) = match bounds(url) {
        Some((q, end)) => (q, end),
        None => {
            let end = url.find('#').unwrap_or(url.len());
            (end, end)
        }
    };
    let mut out = String::with_capacity(url.len() + 16);
    out.push_str(&url[..base_end]);
    for (i, p) in params.iter().enumerate() {
        out.push(if i == 0 { '?' } else { '&' });
        push_escaped(&mut out, &p.name, true);
        // Tên rỗng vẫn ghi '=' để dòng không biến mất khi đang xoá tên để gõ lại.
        if p.eq || !p.value.is_empty() || p.name.is_empty() {
            out.push('=');
            push_escaped(&mut out, &p.value, false);
        }
    }
    out.push_str(&url[frag_start..]);
    *url = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, value: &str, eq: bool) -> Param {
        Param {
            name: name.into(),
            value: value.into(),
            eq,
        }
    }

    #[test]
    fn parse_keeps_raw_text_vars_and_flags() {
        let url = "{{base}}/s?q=a%20b&flag&empty=&id={{id}}#top";
        assert_eq!(
            parse(url),
            vec![
                p("q", "a%20b", true),
                p("flag", "", false),
                p("empty", "", true),
                p("id", "{{id}}", true),
            ]
        );
        assert_eq!(count(url), 4);
    }

    #[test]
    fn no_query_and_question_in_fragment() {
        assert!(parse("http://h/x").is_empty());
        assert!(parse("http://h/x#a?b=1").is_empty());
        assert_eq!(count("http://h/x?"), 0);
    }

    #[test]
    fn round_trip_is_unchanged() {
        for url in [
            "http://h/s?q=a%20b&flag&empty=&id={{id}}#top",
            "http://h/x",
            "http://h/x#f",
            "{{u}}?a=1",
        ] {
            let mut u = url.to_string();
            write(&mut u, &parse(url));
            assert_eq!(u, url);
        }
    }

    #[test]
    fn edit_add_remove_rewrites_query_only() {
        let mut u = "http://h/s?a=1&b=2#frag".to_string();
        let mut ps = parse(&u);
        ps[0].value = "x y".into();
        ps.remove(1);
        ps.push(p("c", "", true));
        write(&mut u, &ps);
        assert_eq!(u, "http://h/s?a=x y&c=#frag");

        write(&mut u, &[]);
        assert_eq!(u, "http://h/s#frag");

        let mut v = "http://h/x#f".to_string();
        write(&mut v, &[p("k", "v", true)]);
        assert_eq!(v, "http://h/x?k=v#f");
    }

    #[test]
    fn new_empty_row_survives_reparse() {
        // Dòng mới (tên rỗng) phải còn ở khung hình sau, không biến mất.
        let mut u = "http://h/x".to_string();
        write(&mut u, &[p("", "", true)]);
        assert_eq!(parse(&u), vec![p("", "", true)]);

        // Xoá hết tên của `?flag` (đang gõ lại) cũng không làm mất dòng.
        let mut f = "http://h/x?flag".to_string();
        let mut ps = parse(&f);
        ps[0].name.clear();
        write(&mut f, &ps);
        assert_eq!(parse(&f).len(), 1);
    }

    #[test]
    fn unchecking_removes_from_url_and_keeps_position() {
        let mut u = "http://h/s?a=1&b=2&c=3#f".to_string();
        let mut off = Vec::new();
        let mut rs = rows(&u, &off);
        rs[1].enabled = false;
        store(&mut u, &mut off, &rs);
        assert_eq!(u, "http://h/s?a=1&c=3#f");
        assert_eq!(
            off,
            vec![Off {
                pos: 1,
                param: p("b", "2", true)
            }]
        );

        // Khung hình sau: dòng tắt vẫn hiện ở giữa, không tích.
        let rs = rows(&u, &off);
        let names: Vec<_> = rs
            .iter()
            .map(|r| (r.param.name.as_str(), r.enabled))
            .collect();
        assert_eq!(names, [("a", true), ("b", false), ("c", true)]);

        // Tích lại: về đúng chỗ cũ trong URL.
        let mut rs = rs;
        rs[1].enabled = true;
        store(&mut u, &mut off, &rs);
        assert_eq!(u, "http://h/s?a=1&b=2&c=3#f");
        assert!(off.is_empty());
    }

    #[test]
    fn off_param_survives_url_edits_and_all_off_clears_query() {
        let mut u = "http://h/s?a=1&b=2".to_string();
        let mut off = Vec::new();
        let mut rs = rows(&u, &off);
        for r in &mut rs {
            r.enabled = false;
        }
        store(&mut u, &mut off, &rs);
        assert_eq!(u, "http://h/s");
        assert_eq!(off.len(), 2);

        // Người dùng gõ thẳng URL mới: param tắt vẫn còn, vị trí vượt quá thì nằm cuối.
        u = "http://h/x?z=9".to_string();
        let rs = rows(&u, &off);
        let names: Vec<_> = rs.iter().map(|r| r.param.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "z"]);
    }

    #[test]
    fn special_chars_typed_are_escaped() {
        let mut u = "http://h/x".to_string();
        write(&mut u, &[p("a=b", "1&2#3=4", true)]);
        assert_eq!(u, "http://h/x?a%3Db=1%262%233=4");
        assert_eq!(parse(&u), vec![p("a%3Db", "1%262%233=4", true)]);
    }
}
