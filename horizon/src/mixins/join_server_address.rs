fn join_server_address(
    screen: &mut Screen,
    id: Option<u8>,
    x: f32,
    y: f32,
    size: (f32, f32),
    saves: &Path,
) -> ::core::ops::ControlFlow<Outcome> {
    match (screen, id) {
        (
            Screen::List {
                servers,
                selected,
                lan,
                ..
            },
            Some(40),
        ) => {
            if let Some((address, is_lan, server_name)) =
                selected.and_then(|i| entry_address(servers, lan, i))
            {
                let rewritten = mod_horizon_neoforge_bridge::rewrite_join_address(&address);
                if rewritten != address.as_str() {
                    return ::core::ops::ControlFlow::Break(Outcome::Connect {
                        address: rewritten.to_owned(),
                        lan: is_lan,
                        server_name,
                    });
                }
            }
        }
        (Screen::Direct { address }, Some(52)) => {
            let raw = direct_address(address);
            let rewritten = mod_horizon_neoforge_bridge::rewrite_join_address(&raw);
            if rewritten != raw.as_str() {
                remember_direct_join(saves, &raw);
                return ::core::ops::ControlFlow::Break(Outcome::Connect {
                    address: rewritten.to_owned(),
                    lan: false,
                    server_name: None,
                });
            }
        }
        (
            Screen::List {
                servers,
                selected,
                lan,
                scroll,
                ..
            },
            None,
        ) => {
            let (w, h) = (size.0.ceil(), size.1.ceil());
            let games = lan.games().len();
            let (top, _bottom, left) = list_area(w, h);
            let row = row_at(servers.len(), games, (x, y), (w, h), scroll.amount);
            if let Some(Row::Server(k)) = row {
                let row_top = top + 2.0 - scroll.amount.trunc() + k as f32 * ROW_HEIGHT;
                let (rx, ry) = ((x - left - 2.0).floor(), (y - row_top - 2.0).floor());
                if over_right_half(rx, ry) {
                    let raw = &servers[k].ip;
                    let rewritten = mod_horizon_neoforge_bridge::rewrite_join_address(raw);
                    if rewritten != raw.as_str() {
                        *selected = Some(k);
                        return ::core::ops::ControlFlow::Break(Outcome::Connect {
                            address: rewritten.to_owned(),
                            lan: false,
                            server_name: Some(servers[k].name.clone()),
                        });
                    }
                }
            }
            let index = match row {
                Some(Row::Server(k)) => Some(k),
                Some(Row::Lan(k)) => Some(servers.len() + k),
                _ => None,
            };
            if let Some(index) = index {
                if *selected == Some(index) {
                    if let Some((address, is_lan, server_name)) =
                        entry_address(servers, lan, index)
                    {
                        let rewritten =
                            mod_horizon_neoforge_bridge::rewrite_join_address(&address);
                        if rewritten != address.as_str() {
                            return ::core::ops::ControlFlow::Break(Outcome::Connect {
                                address: rewritten.to_owned(),
                                lan: is_lan,
                                server_name,
                            });
                        }
                    }
                }
            }
        }
        _ => {}
    }
    ::core::ops::ControlFlow::Continue(())
}
