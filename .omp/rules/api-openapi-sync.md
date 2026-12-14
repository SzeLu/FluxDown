---
description: 改动 fluxdown_api 后需要重新生成 OpenAPI 规范
condition: '[\s\S]'
scope: "tool:edit, tool:write"
globs:
  - '**/native/api/src/**'
interruptMode: never
---

你正在修改 `native/api`（本机 HTTP API）。注意：

- handler 注解（`#[utoipa::path]`）与 `ToSchema` 派生需同步更新；`openapi/generated.rs` 有漂移守卫测试，路由常量与注解不同步会跑挂（`cargo test -p fluxdown_api --features openapi openapi::`）。
- 完成后执行：`cargo run -p fluxdown_api --features openapi --example gen_openapi | tee native/api/openapi.json > website-v2/public/openapi.json`。运行时服务与主机构建默认内嵌 `native/api/openapi.json`，不再编译 utoipa；两份文件必须同步（`--features openapi` 的测试会对比生成结果与内嵌副本）。
- wire 契约（`types.rs`）是 camelCase JSON，CLI/server/扩展共用，字段改名是破坏性变更。
- 语义区分：脚本接管入口走外部下载确认流程；aria2/管理 API 直接建任务无弹框。
