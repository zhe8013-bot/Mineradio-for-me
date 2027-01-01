use super::*;
pub(super) fn routes() -> Router<Arc<ServerState>> {
    Router::new()
        .route("/api/podcast/dj-beatmap", get(beatmap))
        .route("/api/weather/radio", get(weather))
        .route("/api/weather/ip-location", get(location))
        .route("/api/qishui/login/qrcode", get(qishui_code))
        .route("/api/qishui/login/check", get(qishui_check))
}

async fn beatmap(State(s): State<Arc<ServerState>>, Query(q): Query<Params>) -> Api {
    let invalid_url = || bad_request(json!({"error":"Invalid audio url"}));
    let url = reqwest::Url::parse(param(&q, &["url"]).map_err(|_| invalid_url())?)
        .map_err(|_| invalid_url())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.host_str().is_some_and(|host| {
            host.ends_with(".music.126.net") || host.ends_with(".music.163.com")
        })
    {
        return Err(invalid_url());
    }
    let intro = q
        .get("intro")
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|t| t.is_finite() && *t > 0.);
    let mut r = s
        .http
        .client
        .get(url)
        .header("Referer", "https://music.163.com/")
        .timeout(std::time::Duration::from_secs(90))
        .send()
        .await?
        .error_for_status()?;
    let mut data = vec![];
    let bound = if let Some(sec) = intro {
        ((sec.ceil() + 5.) * 64000.).min(128. * 1024. * 1024.) as usize
    } else {
        128 * 1024 * 1024
    };
    while let Some(chunk) = r.chunk().await? {
        if data.len() + chunk.len() > bound {
            if intro.is_some() {
                data.extend_from_slice(&chunk[..bound - data.len()]);
                break;
            }
            return Err(Failure::Code(
                StatusCode::PAYLOAD_TOO_LARGE,
                "PODCAST_TOO_LARGE",
            ));
        }
        data.extend_from_slice(&chunk);
    }
    let map = tokio::task::spawn_blocking(move || {
        mineradio_audio::dj_analyzer::decode_limited(data, None, intro)
    })
    .await
    .map_err(|_| UPSTREAM)?
    .map_err(|_| Failure::Code(StatusCode::UNPROCESSABLE_ENTITY, "DECODE_FAILED"))?;
    let mut out = json!(map);
    if intro.is_some() {
        out["partial"] = json!(true);
        out["partialUntilSec"] = json!(map.duration);
    }
    Ok(Json(json!({"ok":true,"map":out})))
}

async fn location(State(s): State<Arc<ServerState>>) -> Api {
    lookup_location(&s).await.map_err(|_| {
        Failure::Payload(
            StatusCode::BAD_GATEWAY,
            json!({"ok":false,"error":"PROVIDER_UNAVAILABLE","location":null}),
        )
    })
}

async fn lookup_location(s: &ServerState) -> Api {
    let v: Value = s
        .http
        .client
        .get("https://ipwho.is/")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    if v["success"] != true {
        return Err(UPSTREAM);
    }
    Ok(Json(
        json!({"ok":true,"location":{"name":v["city"],"latitude":v["latitude"],"longitude":v["longitude"],"country":v["country"],"timezone":v["timezone"]["id"]}}),
    ))
}
async fn weather(State(s): State<Arc<ServerState>>, Query(q): Query<Params>) -> Api {
    let city = param(&q, &["city", "q"]).unwrap_or("上海");
    let timestamp = || chrono::Utc::now().timestamp_millis();
    let (mut weather, queries) = match forecast(&s, &q, city).await {
        Ok(result) => result,
        Err(_) => (
            json!({"provider":"open-meteo","location":{"name":city,"country":"","admin1":"","latitude":null,"longitude":null,
                "timezone":param(&q,&["timezone"]).unwrap_or("Asia/Shanghai"),"fallback":true},
                "label":"天气暂不可用","weatherCode":null,"temperature":null,"apparentTemperature":null,"humidity":null,
                "precipitation":null,"cloudCover":null,"windSpeed":null,"windGusts":null,"isDay":null,"time":"",
                "error":"PROVIDER_UNAVAILABLE","mood":{"key":"fallback","title":"临时电台","tagline":"天气暂时没有回来，先放一组稳妥的歌",
                "energy":0.54,"warmth":0.55,"focus":0.55,"melancholy":0.35,"keywords":["华语 流行","indie pop","city pop","轻快 歌单","chill pop"]}}),
            vec![
                "孙燕姿 天黑黑",
                "周杰伦 晴天",
                "五月天 温柔",
                "陈奕迅 稳稳的幸福",
            ],
        ),
    };
    weather["updatedAt"] = json!(timestamp());
    let mut songs = Vec::new();
    for seed in &queries {
        if let Ok(data) = s.netease.search(seed, 18, 0, 1).await {
            for row in list(&data, &["/result/songs"]) {
                let song = map_netease_song(row);
                if !songs.iter().any(|other: &Value| other["id"] == song["id"]) {
                    songs.push(song);
                }
            }
            if songs.len() >= 18 {
                break;
            }
        } else {
            break;
        }
    }
    songs.truncate(18);
    Ok(Json(
        json!({"ok":true,"weather":weather,"radio":{"title":weather["mood"]["title"],
        "subtitle":weather["mood"]["tagline"],"seedQueries":queries,"songs":songs,"updatedAt":timestamp()}}),
    ))
}

async fn forecast(
    s: &ServerState,
    q: &Params,
    city: &str,
) -> Result<(Value, Vec<&'static str>), Failure> {
    let coord = |k: &str, max: f64| {
        q.get(k)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.abs() <= max)
    };
    let (lat, lon) = if let (Some(lat), Some(lon)) = (coord("lat", 90.), coord("lon", 180.)) {
        (lat, lon)
    } else {
        let v: Value = s
            .http
            .client
            .get("https://geocoding-api.open-meteo.com/v1/search")
            .query(&[("name", city), ("count", "1"), ("language", "zh")])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let place = &v["results"][0];
        (
            place["latitude"].as_f64().ok_or(INVALID)?,
            place["longitude"].as_f64().ok_or(INVALID)?,
        )
    };
    let v: Value = s
        .http
        .client
        .get("https://api.open-meteo.com/v1/forecast")
        .query(&[
            ("latitude", lat.to_string()),
            ("longitude", lon.to_string()),
            ("current", "temperature_2m,apparent_temperature,relative_humidity_2m,precipitation,cloud_cover,wind_speed_10m,wind_gusts_10m,weather_code,is_day".into()),
            ("timezone", "auto".into()),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let now = &v["current"];
    let (key, condition, seed) = match now["weather_code"].as_u64().ok_or(UPSTREAM)? {
        71..=77 | 85..=86 => ("snow", "雪", "下雪 冬日 钢琴"),
        51..=70 | 80..=84 | 95.. => ("rain", "雨", "雨天 治愈 民谣"),
        _ if now["is_day"] == 0 => ("night", "夜晚", "夜晚 舒缓 轻音乐"),
        0..=1 => ("sunny", "晴", "晴天 活力 流行"),
        _ => ("cloudy", "多云", "阴天 放松 爵士"),
    };
    Ok((
        json!({"provider":"open-meteo","city":city,"latitude":lat,"longitude":lon,
        "location":{"name":city,"latitude":lat,"longitude":lon,"timezone":v["timezone"]},
        "temperature":now["temperature_2m"],"condition":condition,"label":condition,
        "weatherCode":now["weather_code"],"isDay":now["is_day"] == 1,"time":now["time"],
        "apparentTemperature":now["apparent_temperature"],"humidity":now["relative_humidity_2m"],
        "precipitation":now["precipitation"],"cloudCover":now["cloud_cover"],"windSpeed":now["wind_speed_10m"],
        "windGusts":now["wind_gusts_10m"],"mood":{"key":key,"title":format!("{city} · {condition}"),"tagline":seed,"keywords":[seed]}}),
        vec![seed],
    ))
}

const PASSPORT: &str = "https://api.qishui.com";
async fn qishui_code(State(s): State<Arc<ServerState>>) -> Api {
    let v: Value = s
        .http
        .client
        .get(format!("{PASSPORT}/passport/web/get_qrcode/"))
        .query(&[
            ("aid", "386088"),
            ("next", PASSPORT),
            ("need_logo", "false"),
            ("need_short_url", "false"),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let d = &v["data"];
    let token = d["token"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or(UPSTREAM)?;
    let image = d["qrcode"]
        .as_str()
        .filter(|s| s.starts_with("data:image/"))
        .ok_or(UPSTREAM)?;
    let second = mineradio_providers::douyin_scan_url(&text(&d["qrcode_index_url"]), "Windows-PC")
        .and_then(|url| mineradio_providers::render_qr_svg_data_url(&url, 280))
        .ok();
    s.qr_tokens
        .lock()
        .await
        .insert("qishui".into(), (token.into(), std::time::Instant::now()));
    Ok(Json(
        json!({"qrcode":image,"douyinQrcode":second,"token":token}),
    ))
}
async fn qishui_check(State(s): State<Arc<ServerState>>, Query(q): Query<Params>) -> Api {
    let token = param(&q, &["token"])?;
    let mut tokens = s.qr_tokens.lock().await;
    if !tokens
        .get("qishui")
        .is_some_and(|(saved, at)| saved == token && at.elapsed().as_secs() < 180)
    {
        return Err(INVALID);
    }
    let r = s
        .http
        .client
        .post(format!("{PASSPORT}/passport/web/check_qrconnect/"))
        .query(&[("aid", "386088")])
        .form(&[
            ("token", token),
            ("need_logo", "false"),
            ("need_short_url", "false"),
            ("is_frontier", "true"),
            ("is_new_login", "1"),
            ("next", PASSPORT),
        ])
        .send()
        .await?
        .error_for_status()?;
    let session_header = r
        .cookies()
        .filter(|c| {
            matches!(c.name(), "sessionid" | "sessionid_ss" | "sid_tt") && !c.value().is_empty()
        })
        .map(|c| format!("{}={}", c.name(), c.value()))
        .collect::<Vec<_>>()
        .join("; ");
    let v: Value = r.json().await?;
    let d = &v["data"];
    let mut fields = mineradio_providers::common::parse_cookie_map(&session_header);
    if let Some(raw) = d["session_cookie"].as_str() {
        fields.extend(mineradio_providers::common::parse_cookie_map(raw));
    }
    let session = mineradio_providers::qishui::session_fields(&fields).unwrap_or_default();
    if d["error_code"] == 0
        && matches!(text(&d["status"]).as_str(), "3" | "confirmed")
        && !session.is_empty()
    {
        let profile = s.qishui.verify_session(&session).await?;
        s.qishui.set_cookie(&session)?;
        tokens.remove("qishui");
        return Ok(Json(profile));
    }
    Ok(Json(
        json!({"loggedIn":false,"status":d["status"],"errorCode":d["error_code"],"expired":d["error_code"]==2}),
    ))
}
