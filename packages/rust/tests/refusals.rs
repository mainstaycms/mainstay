use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

const API: &str = "/api/mainstay";

const REFUSED_GETS: [(&str, u16); 6] = [
    ("/types/%ff", 400),
    ("/nope", 404),
    ("/types/nope", 404),
    ("/entries/blog_post/999999", 404),
    ("/entries/blog_post/abc", 404),
    ("/entries/blog_post?perPage=0", 422),
];

fn assert_json_refusal(response: &TestResponse, status: u16) {
    response
        .assert_status(status)
        .assert_header("content-type", "application/json")
        .assert_json_path_where("message", |message: String| !message.is_empty());
    assert_eq!(response.json().as_object().map(|body| body.len()), Some(1));
}

#[laravel::test]
async fn a_refusal_is_json_without_an_accept_header(app: Application) -> laravel::Result<()> {
    for (path, status) in REFUSED_GETS {
        assert_json_refusal(&app.get(format!("{API}{path}")).await, status);
    }

    let wrong_method = app.post(format!("{API}/types")).await;
    assert_json_refusal(&wrong_method, 405);
    wrong_method.assert_header("allow", "GET,HEAD");

    Ok(())
}

#[laravel::test]
async fn a_refusal_is_json_when_html_is_asked_for(app: Application) -> laravel::Result<()> {
    for (path, status) in REFUSED_GETS {
        let response = app.get(format!("{API}{path}")).header("accept", "text/html").await;
        assert_json_refusal(&response, status);
    }

    let wrong_method = app.post(format!("{API}/types")).header("accept", "text/html").await;
    assert_json_refusal(&wrong_method, 405);
    wrong_method.assert_header("allow", "GET,HEAD");

    Ok(())
}
