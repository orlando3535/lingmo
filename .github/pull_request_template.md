## Summary

<!-- 这个 PR 改变了什么？为什么？ -->

## Verification

- [ ] `cargo fmt --check`
- [ ] `cargo test --all-targets`
- [ ] `cargo test --all-targets --no-default-features`（如改动不依赖 OCCT 也请跑）
- [ ] 相关 HTTP/MCP 冒烟测试（如改服务端/协议）
- [ ] 新行为有正向测试和错误测试

## Kernel / precision

<!-- 是否改动 Kernel trait、OCCT/Manifold 后端、截面/HLR/机械特征？哪些是精确路径，哪些仍近似或被委托？ -->

## Docs

- [ ] 更新 `docs/` 与 `README.md`（如适用）
- [ ] 更新 `CHANGELOG.md`
- [ ] 更新版本与缓存命名空间（发版时）
