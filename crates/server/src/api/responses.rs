//! Responses with a status code other than 200, documented in the OpenAPI spec.

use cot::aide::openapi::{MediaType, Operation, Response as ApiResponse, SchemaObject, StatusCode};
use cot::json::Json;
use cot::openapi::{ApiOperationResponse, RouteContext};
use cot::response::{IntoResponse, Response};
use schemars::{JsonSchema, SchemaGenerator};

/// `201 Created` with the created entity as JSON.
pub(crate) struct Created<T>(pub(crate) T);

impl<T: serde::Serialize> IntoResponse for Created<T> {
    fn into_response(self) -> cot::Result<Response> {
        Json(self.0)
            .with_status(cot::StatusCode::CREATED)
            .into_response()
    }
}

impl<T: JsonSchema> ApiOperationResponse for Created<T> {
    fn api_operation_responses(
        _operation: &mut Operation,
        _route_context: &RouteContext<'_>,
        schema_generator: &mut SchemaGenerator,
    ) -> Vec<(Option<StatusCode>, ApiResponse)> {
        let mut response = ApiResponse {
            description: "Created".to_owned(),
            ..Default::default()
        };
        response.content.insert(
            "application/json".to_owned(),
            MediaType {
                schema: Some(SchemaObject {
                    json_schema: T::json_schema(schema_generator),
                    external_docs: None,
                    example: None,
                }),
                ..Default::default()
            },
        );
        vec![(Some(StatusCode::Code(201)), response)]
    }
}

/// `204 No Content`.
pub(crate) struct NoContent;

impl IntoResponse for NoContent {
    fn into_response(self) -> cot::Result<Response> {
        ().with_status(cot::StatusCode::NO_CONTENT).into_response()
    }
}

impl ApiOperationResponse for NoContent {
    fn api_operation_responses(
        _operation: &mut Operation,
        _route_context: &RouteContext<'_>,
        _schema_generator: &mut SchemaGenerator,
    ) -> Vec<(Option<StatusCode>, ApiResponse)> {
        vec![(
            Some(StatusCode::Code(204)),
            ApiResponse {
                description: "No Content".to_owned(),
                ..Default::default()
            },
        )]
    }
}

/// A response with a cookie set or cleared, documented as the response it wraps.
pub(crate) struct WithCookie<T>(pub(crate) T, pub(crate) Option<&'static str>);

impl<T: IntoResponse> IntoResponse for WithCookie<T> {
    fn into_response(self) -> cot::Result<Response> {
        let mut response = self.0.into_response()?;
        if let Some(cookie) = self.1 {
            response.headers_mut().append(
                cot::http::header::SET_COOKIE,
                cot::http::HeaderValue::from_static(cookie),
            );
        }
        Ok(response)
    }
}

impl<T: ApiOperationResponse> ApiOperationResponse for WithCookie<T> {
    fn api_operation_responses(
        operation: &mut Operation,
        route_context: &RouteContext<'_>,
        schema_generator: &mut SchemaGenerator,
    ) -> Vec<(Option<StatusCode>, ApiResponse)> {
        T::api_operation_responses(operation, route_context, schema_generator)
    }
}
