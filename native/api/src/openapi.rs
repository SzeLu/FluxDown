//! OpenAPI 3.1 规范。
//!
//! 默认构建不编译 `utoipa` 与 69 个 handler 注解，直接内嵌仓库里的规范文件
//! （`native/api/openapi.json`，与 `website-v2/public/openapi.json` 同一份内容）；
//! 需要重新生成时用 `--features openapi` 跑 `gen_openapi`。

#[cfg(feature = "openapi")]
mod generated;

/// 返回 OpenAPI 3.1 规范 JSON。
#[cfg(feature = "openapi")]
#[must_use]
pub fn openapi_json() -> String {
    generated::openapi_json()
}

/// 返回内嵌的 OpenAPI 3.1 规范 JSON。
#[cfg(not(feature = "openapi"))]
#[must_use]
pub fn openapi_json() -> String {
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/openapi.json")).to_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_spec_is_valid_openapi() {
        let spec: serde_json::Value =
            serde_json::from_str(&super::openapi_json()).expect("embedded spec parses");
        assert_eq!(spec["openapi"], "3.1.0");
        assert!(
            spec["paths"]
                .as_object()
                .is_some_and(|paths| !paths.is_empty())
        );
    }
}
