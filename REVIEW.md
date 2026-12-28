<!-- posql-review: source-branch=g97/a-tds reviewed-commit=9a42049c79779942f5ffe1f75a3d6cf073a0529b updated=2026-12-28T19:22:08Z -->
# Review: `g97/a-tds`

**Commit đã review:** `9a42049` · **So với:** `plan/g9.7` (`5c7e8be`, nền kế hoạch đã chốt)

**Lưu ý về cách G9.7 tổ chức nhánh.** Cross-merge liên tục. `git log g97/a-tds ^plan/g9.7 ^g97/b-compiler ^g97/c-postgres ^g97/d-integration` còn lại 8 commit A thực sự sở hữu (`9a42049`, `f92fdbb`, `c664ef0`, `ff24cdb`, `798082a`, `dbe5694`, `9b300ab`, `ab5cb1e` — tiền tố `test(tds)`/`test(server)`/`feat(server)`), cộng các merge kéo nền B/C/D về sớm. Review đọc `crates/posql-server/src/{config,main,orm_lab,typed_rpc,typed_rpc/orm}.rs`, `crates/posql-tds/src/rpc.rs`.

## Luồng xử lý: không viết lại gì ở tầng giải mã TDS, chỉ mở cổng format và thêm một oracle tùy chọn

`config.rs::uses_typed_binds` mở `2..=7`; `main.rs` giữ nguyên "formats 4 through 7 extend SQL, keeping the format 3 TDS scalar contract" — tức bộ giải mã scalar TDS của format 3 (G9.3) vẫn phục vụ nguyên vẹn cho format 7, không có đường giải mã mới. Việc "mở cú pháp" hoàn toàn nằm ở B (compiler)/C (PG), A chỉ cần mở cổng. `orm_lab.rs` (199 dòng, mới) lặp lại đúng khuôn mẫu `paging_lab.rs` của G9.6: sau `#[cfg(feature = "catalog-lab")]`, chỉ kích hoạt khi biến môi trường `POSQL_LAB_ORM` có giá trị, không ghi SQL/giá trị/tên vào event sink ("No names, SQL or values from the request or the lab oracle are written to the event sink" — chú thích đầu file, một bước chủ động hơn so với G9.6 vốn chỉ nói chung chung).

## RPC-97/META-97: phát lại đúng văn bản đã công bố trong kế hoạch, không gõ lại tay

`typed_rpc/orm.rs::commands()` đọc thẳng `include_str!("../../../../docs/g9.7/commands.jsonl")` — cùng file tôi đã dùng để tự biên dịch `preflight.rs` khi review `plan/g9.7`. Hàm `frame()` dựng khung RPC thật cho cả ba kiểu (`Int`/`NVarChar(50)`/`Decimal(12,2)`), với collation Unicode đúng byte (`0xe7, 100, 0, 9, 4, 0xd0, 0, 0x34` cho nvarchar) và một biến thể `reverse` cho decimal (mã hóa cùng một hệ số thập phân ở hai độ rộng byte khác nhau, `width = if reverse {9} else {17}`) — tức test không chỉ phát một dạng bytes "điển hình" mà còn phủ ít nhất hai cách driver có thể mã hoá cùng giá trị, khớp "Tedious dùng số JavaScript khi truyền decimal" mà `results.md` nhắc tới.

## Rủi ro / góp ý

1. `orm_lab.rs` tiếp tục không bị cô lập bằng kiểm tra runtime nào ngoài biến môi trường (giống nhận xét tôi từng nêu cho `paging_lab.rs` ở G9.6) — nhưng lần này đã tự khẳng định rõ ràng hơn trong chú thích đầu file về việc không ghi dữ liệu nhạy cảm, nên rủi ro thực tế thấp hơn.
2. Đã xác nhận có: commit `798082a` ("cover Unicode prefix cache, cancellation and draining of a real typed page") thêm `tests/clients/orm/life97.py` (216 dòng) và `tedious/life97.mjs` (116 dòng) — kiểm huỷ giữa chừng cụ thể cho một trang ORM mới (tiền tố Unicode có cache), không chỉ tái dùng nguyên văn hạ tầng cancel cũ của G9.5/G9.6 mà viết ca riêng cho LIFE-97.

## Đã chạy kiểm để xác minh

Từ worktree sạch, target riêng (xem ghi chú ở review `g97/integration` về vì sao không dùng chung target giữa các worktree) tại `9a42049`: `cargo test --locked --workspace --all-features` → 345 passed, 13 ignored. `cargo clippy --workspace --all-targets --all-features -- -D warnings` và `cargo fmt --all --check` đều sạch.

## Kết luận

Không có vấn đề chặn. Phần A nhỏ gọn, không viết lại tầng giải mã TDS, test RPC/META lấy đúng văn bản từ tài liệu kế hoạch (cùng nguồn tôi đã tự xác minh khi review `plan/g9.7`), và oracle mới cẩn trọng hơn về việc không ghi dữ liệu nhạy cảm so với tiền lệ G9.6.
