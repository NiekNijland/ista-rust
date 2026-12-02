const QUERY_STOPS: [char; 5] = ['"', '\'', '<', '>', ')'];

fn is_path_char(c: char) -> bool {
    !c.is_whitespace() && !matches!(c, '?' | '#') && !QUERY_STOPS.contains(&c)
}

fn is_query_char(c: char) -> bool {
    !c.is_whitespace() && !QUERY_STOPS.contains(&c)
}

fn scheme_len(chars: &[char], at: usize) -> usize {
    let rest: String = chars
        .iter()
        .skip(at)
        .take(8)
        .collect::<String>()
        .to_lowercase();

    if rest.starts_with("https://") {
        8
    } else if rest.starts_with("http://") {
        7
    } else {
        0
    }
}

/// Removes the query string and fragment of every `http(s)` URL in a message. Transport errors
/// echo the request URL, which for the login flow carries one-time session parameters.
pub(crate) fn strip_url_queries(message: &str) -> String {
    let chars: Vec<char> = message.chars().collect();
    let mut output = String::with_capacity(message.len());
    let mut index = 0;

    while let Some(&current) = chars.get(index) {
        let scheme = scheme_len(&chars, index);
        let path_len = chars
            .iter()
            .skip(index + scheme)
            .take_while(|c| is_path_char(**c))
            .count();

        if scheme == 0 || path_len == 0 {
            output.push(current);
            index += 1;
            continue;
        }

        let url_end = index + scheme + path_len;
        output.extend(chars.iter().skip(index).take(scheme + path_len));
        index = url_end;

        if chars.get(index).is_some_and(|c| matches!(c, '?' | '#')) {
            let query_len = chars
                .iter()
                .skip(index + 1)
                .take_while(|c| is_query_char(**c))
                .count();
            index += 1 + query_len;
        }
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_query_and_fragment_of_urls() {
        assert_eq!(
            strip_url_queries(
                "error sending request for url (https://mijn.ista.nl/home/login?session_code=SECRET&x=1#frag)"
            ),
            "error sending request for url (https://mijn.ista.nl/home/login)"
        );
        assert_eq!(
            strip_url_queries("HTTP://a.b/c?d=e and https://f.g/h?i"),
            "HTTP://a.b/c and https://f.g/h"
        );
    }

    #[test]
    fn leaves_other_text_alone() {
        assert_eq!(
            strip_url_queries("plain ? text # here"),
            "plain ? text # here"
        );
        assert_eq!(strip_url_queries("https://?x"), "https://?x");
        assert_eq!(strip_url_queries("https://a.b/c"), "https://a.b/c");
        assert_eq!(strip_url_queries(""), "");
    }
}
