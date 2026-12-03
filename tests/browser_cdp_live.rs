// Живая проверка CDP-сессии: без поднятого Chrome (--remote-debugging-port=9222) тест
// пропускается, офлайн-сборка от него не зависит. Проверяет то, чего HTTP-части CDP не дают:
// handshake WebSocket, кадр с командой и ответ по id.

use std::time::Duration;

#[tokio::test]
async fn cdp_command_answers_when_the_browser_is_up() {
    let base = harness::browser::DEFAULT_CDP;
    let tabs = match tokio::time::timeout(Duration::from_secs(3), harness::browser::tabs(base)).await {
        Ok(Ok(t)) => t,
        _ => return, // CDP не отвечает → пропускаем
    };
    let page = match tabs.iter().find(|t| t.ty == "page") {
        Some(t) => t,
        None => return, // вкладок нет → пропускаем
    };

    let value = harness::browser::eval_string(base, &page.id, "1+1").await.unwrap();
    assert_eq!(value, "2", "Runtime.evaluate по WebSocket-сессии");

    let snap = harness::browser::read_page(base, &page.id).await.unwrap();
    assert_eq!(snap.id, page.id);
    assert!(!snap.url.is_empty(), "адрес страницы должен прийти");
}

#[tokio::test]
async fn navigate_is_refused_when_cdp_is_down() {
    // порт закрыт → ошибка, а не паника: панель должна показывать причину
    let err = harness::browser::navigate("http://127.0.0.1:9444", "X", "https://example.com")
        .await
        .unwrap_err();
    assert!(err.to_string().contains("не подключился"), "{err}");
}
