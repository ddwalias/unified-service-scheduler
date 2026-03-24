use axum::Router;
use http::header::HeaderName;
use tower_http::{
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    trace::TraceLayer,
};
use utoipa_swagger_ui::SwaggerUi;

use crate::{routes, state::AppState};

pub fn build_app(state: AppState) -> Router {
    let request_id_header = HeaderName::from_static("x-request-id");
    let (api_router, openapi) = routes::router().split_for_parts();

    let app = api_router.merge(SwaggerUi::new("/swagger-ui").url("/apidoc/openapi.json", openapi));

    app
        .layer(PropagateRequestIdLayer::x_request_id())
        .layer(SetRequestIdLayer::new(request_id_header, MakeRequestUuid))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
