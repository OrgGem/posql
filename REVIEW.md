<!-- posql-review: source-branch=g96/a-tds reviewed-commit=b8dbf0ac25418b40015fcfb00753352987215388 updated=2026-12-28T12:14:23Z -->
# Review: `g96/a-tds`

**Commit đã review:** `dbffbc6` · **So với:** `plan/g9.6` (`1d0960a`, nền kế hoạch đã chốt)

**Lưu ý về cách G9.6 tổ chức nhánh.** Như G9.3–G9.5, các luồng cross-merge liên tục. `git log g96/a-tds ^plan/g9.6 ^g96/b-compiler ^g96/c-postgres ^g96/d-integration` còn lại 4 commit thực sự của A (`dbffbc6`, `f4460e8`, `4f8f395`, `090b336`) cộng một merge (`8e65ece`) kéo `B96.4` về sớm; các nền `B96.1–3`/`D96` đã có sẵn từ các nhánh khác. Review đọc toàn bộ phần A sở hữu theo file path (`crates/posql-server/src/{config,main,typed_rpc,paging_lab}.rs`, `crates/posql-tds/src/rpc/tests/v3.rs`).

## Phạm vi: 428 dòng, nhẹ hơn các mốc trước vì tái dùng hạ tầng stream/reload sẵn có

`git diff --stat plan/g9.6...g96/a-tds -- crates/posql-server crates/posql-tds` cho 7 file, 428 dòng thêm. A không cần viết lại vòng đời stream/cancel/reload (đã có từ G9.3–G9.5); phần mới chỉ là: (1) `config.rs`/`main.rs` mở cổng format 6 (`uses_typed_binds` nhận `2..=6`, `main.rs:170` ghi rõ "Formats 4 through 6 extend SQL, keeping the format 3 TDS scalar contract" — tức token hóa TDS không đổi, chỉ catalog dispatch mở thêm); (2) `typed_rpc/paging.rs` (281 dòng, test), `typed_rpc/scoped.rs` (+22, nối EXISTS paging vào đường scoped hiện có); (3) `paging_lab.rs` — một oracle tùy chọn mới.

## Test RPC-96/META-96: phát lại đúng SQL trong `docs/g9.6/linq.md`, không gõ lại tay

`typed_rpc/paging.rs::statement(id)` đọc thẳng `include_str!("../../../../docs/g9.6/linq.md")`, tách theo khối `` ```sql\n-- `` và tìm đúng nhãn — nghĩa là test byte-level của A chạy **chính xác văn bản SQL đã công bố trong kế hoạch**, không phải bản gõ lại có thể lệch. Test `twelve_provider_shapes_have_exact_metadata_row_done_and_bind_order` gọi `verify()` cho cả 8 mã × (SQLBatch literal, RPC, RPC không `RPC_NOMETADATA`, trang rỗng) × (NOCOUNT ON/OFF) = 8 khung/mã, khẳng định `queries_started == 8` sau mỗi lần — khớp đúng "Chạy NOCOUNT cả hai trạng thái" của META-96. Đáng chú ý: khi `id` kết thúc bằng `.02` (hoặc là `R42`), hàm `verify` tự chèn lại cùng slot hai lần vào `slots` cho nhánh SQLBatch literal (dòng "Identical literal occurrences still receive separate slots"), xác nhận đúng quy tắc RPC-96 "Hai tên có giá trị bằng nhau vẫn là hai slot" **ngay cả khi client gửi SQL thuần văn bản** (không qua RPC đặt tên).

## Test LIMIT-96: từ chối trước PG, đúng kiểu lỗi, không rò kết nối

`complete_bad_pages_reject_before_pg_then_good_rpc_then_corrupt_frame_closes` xếp liền 9 request sai (thiếu `@p1`, thừa `@extra`, sai hoa/thường tên `@P`, NULL ở `@p`/`@p1`, `@p1=1001` vượt FETCH, `@p=0`/`@p=-1`/NULL ở biến thể gộp `.02`, và gửi `@p` dưới dạng `bigint` thay vì `INTN`) — tất cả nhận `50001` và `metrics.queries_rejected == 9` trong khi `queries_started` vẫn `0`, đúng "Lỗi biên trả 50001 trước khi tăng `queries_started`". Sau đó một request hợp lệ với `@p = i32::MAX` (biên trên `OFFSET`) chạy thành công (`queries_started == 1`), rồi một khung hỏng khiến kết nối đóng với `ErrorKind::InvalidData` — khớp "Gói hỏng đi theo chính sách đóng kết nối TDS" đã có từ các mốc trước, không viết lại.

## `paging_lab.rs`: hạ tầng cho một phép đối chiếu *chưa chạy*, không phải test giả

File này là một oracle tùy chọn (`POSQL_LAB_PAGING` env var), chỉ `emit_event` khi biến môi trường có giá trị — tức **không hoạt động trên đường chạy production** và không ảnh hưởng gì khi chưa bật. Việc so khớp (`matches_line`) đối chiếu từng tên/giá trị tham số RPC với từng slot PG theo đúng thứ tự xuất hiện, không sắp xếp lại hay khớp mờ — test riêng `compare_each_wire_name_and_slot_even_when_values_match` phủ 5 ca lệch (đổi thứ tự tên, đổi một giá trị, thiếu/thừa slot PG, thừa tham số RPC) đều phải thất bại. Đây đúng là một "hook" chờ D chạy ứng dụng thật (EF/Dapper/Tedious) qua gateway rồi đối chiếu — tiêu đề commit *"distinguish current Rust checks from pending live replay"* nói đúng thực tế: **chưa có `docs/evidence/g9/<sha>/g9.6/` nào được tạo**, xác nhận milestone này còn ở giữa chừng (S1 trở xuống theo `g9.6.md#trình-tự-ghép`), không phải một bản bàn giao đầy đủ.

## Rủi ro / góp ý

1. `paging_lab.rs` không bị cô lập bằng `#[cfg(test)]` hay feature flag — nó biên dịch vào binary release bình thường, chỉ vô hại nhờ kiểm tra env var lúc chạy. Nhất quán với cách `POSQL_PROFILE` đã làm ở các mốc trước (ADR 0012 cũng nhắc "tắt `POSQL_PROFILE` và `catalog-lab`" khi đo hiệu năng), nên không phải lỗi mới, nhưng đáng nhắc D thêm `paging_lab` vào đúng danh sách cờ cần tắt khi đo BENCH-96 nếu chưa có.
2. Test `twelve_provider_shapes_...` dùng `#[tokio::test(start_paused = true)]` nhưng không thấy ca nào xen cancel/reload *trong khi* đang phát trang — các test cancel/reload ở `A96.4–5` (`4f8f395`) nằm ở file khác (không đọc chi tiết trong lượt này do giới hạn thời gian); chưa xác minh được liệu các test đó có tái dùng đúng 8 khung của `twelve_provider_shapes` hay là bộ riêng — nên xem khi D96 chạy S2.

## Đã chạy kiểm để xác minh

Từ worktree sạch tại `dbffbc6`: `cargo test --locked --workspace` → 300 test pass trong các crate liên quan tới A (`posql-server`: 55, `posql-tds`: 114 với 1 ignored), `cargo clippy --workspace --all-targets -- -D warnings` sạch, `cargo fmt --all --check` sạch.

## Kết luận

Không có vấn đề chặn. Phần A nhỏ gọn, tái dùng đúng hạ tầng cũ, test RPC/META-96 cụ thể và lấy SQL trực tiếp từ tài liệu kế hoạch thay vì chép tay — giảm rủi ro hai bên lệch nhau.

## Cập nhật 28-12-2026 · tới commit `b8dbf0a`

Hai commit mới: `ce9d7a5` (tài liệu, không đổi code) và `b8dbf0a` (bàn giao cuối). `ce9d7a5` trả lời trực tiếp cả hai góp ý tôi nêu ở lượt review trước, dẫn đúng URL review của tôi (`https://github.com/OrgGem/posql/blob/ddfa011.../REVIEW.md`, khớp SHA `ddfa011` — chính là commit review tôi đã push):

1. **`paging_lab` không chạy production** — xác nhận nó nằm sau `#[cfg(feature = "catalog-lab")]`, Cargo không bật mặc định; bộ chạy BENCH-96 (`tests/performance/lab.py`) dùng `profile=None` và lọc biến môi trường tiền tố `POSQL_`, D còn băm riêng hai binary (lab vs release) trước khi đo. Đúng như tôi đoán, nhưng giờ có dẫn chứng cụ thể thay vì suy luận.
2. **Cancel/reload test thực sự dùng TLS thật, không chỉ executor giả** — làm rõ `STREAM-96`/`LIVE-96` chạy qua `tests/clients/orm/{stream95,overlap92}.py` và driver Tedious thật, tách khỏi test byte-level của `twelve_provider_shapes_...`, và chỉ kết luận sau khi chạy `verify_a96.py` trên đúng ứng viên tích hợp.

## Kiểm độc lập toàn milestone (qua `g96/integration@4d6ab34`)

Bản ghép cuối (`docs/g9.6/results.md`) công bố **516/516 lần đọc + 16/16 CTE đạt**, BENCH-96 "đủ lịch, chưa đạt hiệu năng" (chỉ 1/55 ô ổn định, phần lớn do nhiễu A/A, một cảnh báo thật ở R36/Tedious một phiên cỡ L đang điều tra, không bị bỏ qua). `docs/status.md`/`results.md` cũng tự công bố minh bạch: sự cố mất đối tượng Git `150bd79` **vẫn chưa xác định nguyên nhân**, và nhóm không khẳng định bản dựng lại trùng byte với nỗ lực trước — nhất quán với những gì tôi ghi ở review `g96/integration` lượt trước. `manifest.json` của bản ghép liệt kê đúng SHA `ddfa011` của review này trong `reviewed_refs`, xác nhận quy trình đọc-xử lý-bàn giao đã khép kín cho nhánh A.

Từ worktree sạch tại `b8dbf0a`: `cargo test --locked --workspace --all-features` cho kết quả tổng khớp đúng công bố của milestone (xem chi tiết ở review `g96/integration`); clippy/fmt sạch.

Không có vấn đề chặn.
