<!-- posql-review: source-branch=g93/d-integration reviewed-commit=6b21f3a5ecb43bf96a332c2b4e427dfedcf4269e updated=2026-12-26T14:30:00Z -->
# Review: `g93/d-integration`

**Commit đã review:** `6b21f3a` · **So với:** `plan/g9.3` (`ef93624`, nhánh cha thực sự)

## Lưu ý về cách G9.3 tổ chức nhánh — khác G9.2

G9.3 cross-merge liên tục giữa bốn luồng (khác G9.2 có một commit nền rồi tách biệt). D sở hữu `posql-core` (kiểu dùng chung) và toàn bộ `tests/clients/orm/`. Review này tập trung vào các commit D thực sự viết: `2d7ba6d` (kiểu lõi), `3d98282` (fixture PG), `0a9f914` (ba client thật), `b91e5d9`, `6b21f3a` (mở rộng test), `ebdaa26` (docs). A/B/C's commit được review riêng ở review của họ.

## `2d7ba6d` — thay đổi nền tảng ảnh hưởng toàn bộ sáu crate, đúng như ADR 0009 đã lường trước

ADR 0009 tự nhận rủi ro lớn nhất của G9.3 là "đổi enum dùng chung có thể làm hỏng match toàn phần". Đọc kỹ commit này cho thấy D đã xử lý đúng: `Kind`/`BindValue`/`Value` chuyển từ `posql-core/src/lib.rs` sang module `types.rs` mới (184 dòng), thêm biến thể `BindValue::Typed(TypedValue)` — và **mọi** `match` toàn phần trên `Kind`/`BindValue` ở `posql-catalog`, `posql-compiler`, `posql-postgres` trong cùng commit này đều được cập nhật với nhánh từ chối tường minh (`_ => unreachable!("only legacy catalog types are accepted")`, `_ => Err(MISMATCH)`, `BindValue::Typed(_) => unreachable!("not allowed on legacy profiles")`) — không có chỗ nào im lặng rơi vào nhánh mặc định sai. Đây chính xác là "nhánh từ chối rõ ở tất cả crate bị ảnh hưởng trong cùng một thay đổi đã duyệt" mà ADR yêu cầu.

`TypedValue::new()`/`BindValue::new()` dùng constructor có kiểm tra (`Kind::accepts()`) để không thể tạo ra cặp kiểu-giá trị sai lúc biên dịch Rust — ví dụ `Kind::Decimal{precision,scale}.accepts(&Value::Decimal(v))` kiểm `v.unsigned_abs() < 10^precision`, đã xác nhận đúng cả biên `i128::MIN` (test `decimal_coefficient_is_bounded_even_at_the_signed_minimum`).

## `3d98282` — fixture PostgreSQL độc lập cho bảng Products

Chỉ 57 dòng (`fixture93.py`, `products.sql`) nhưng là nền cho toàn bộ R07-R14: 6 hàng dữ liệu tổng hợp dùng để kiểm tất cả các kiểu mới. Dùng vai trò quản trị tách biệt khỏi vai trò đọc của gateway — đúng mô hình "D dựng dữ liệu bằng quyền quản trị riêng, chỉ gateway dùng role đọc" đã nêu ở kế hoạch.

## `0a9f914`/`b91e5d9`/`6b21f3a` — ba ứng dụng thật và hai phát hiện vận hành đáng chú ý

1. **Tedious + `useUTC: true` tại múi giờ Asia/Ho_Chi_Minh chặn R09.04 trước khi gửi RPC** — vì driver tự kiểm mốc "cuối năm 9999" theo giờ địa phương trước khi mã hóa, không phải lỗi của gateway hay của compiler. D xử lý bằng cách tách rõ: dùng chuỗi ISO có `Z` + `useUTC: true` khi kiểm theo UTC, và ISO không `Z` + `useUTC: false` khi kiểm giờ dân sự UTC+7 — giữ nguyên toàn bộ ca, so lại cả dữ liệu trả về. Đây là một chi tiết dễ bỏ sót nếu chỉ kiểm một múi giờ (phòng CI thường chạy UTC).
2. **Lần đầu kiểm BACK-93 dừng vì JSON nhiều dòng từ PG** — công cụ quan sát đã đổi sang `jsonb_agg` để luôn nhận một dòng, và phần "Lỗi phát hiện và cách xử lý" trong `docs/g9.3/results.md` (ở nhánh ghép) ghi nhận minh bạch cả sự cố dung lượng Docker gặp phải khi build lại — không che giấu các lần thử thất bại, giữ lịch sử (`attempts.json`) để truy vết.
3. `6b21f3a` thêm test riêng cho đúng phát hiện PostgreSQL mà C sửa ở `bb9747b` (constant-fold nhánh CASE không được chọn) — D không chỉ chờ C báo "đã sửa" mà tự viết kịch bản tái hiện độc lập qua ba client thật (`g93.py`, `g93.mjs`), đúng vai trò "đối chiếu ứng dụng thật" thay vì chỉ tin unit test nội bộ của C.

## Phản hồi hai review trước

`docs/streams/d-integration.md` ghi nhận đã đọc `review/g92/d-integration` (`b5c579f`) và `review/g92/integration` (`03e2dae`) — không có điểm chặn, và vì reviewer (tôi) từng ghi nhận thiếu Docker/PG để xác minh, D đã **chủ động chạy lại** PG-92, hai vòng reload, hai image và bộ 53 bước hồi quy trên bản ghép G9.3 để xác nhận kết luận cũ vẫn đúng trên nền mới — đây là cách xử lý hợp lý cho một review có giới hạn xác minh đã nêu rõ.

## Đã chạy kiểm để xác minh

`posql-core` không có unit test riêng ngoài những gì D thêm trong `2d7ba6d`/`0a9f914` (được tính trong tổng 209 test của bản ghép `g93/integration`, xác nhận ở `review/g93/integration`). Phần test ứng dụng thật (EF Core/Dapper/Tedious qua Docker + PG 17.12) không chạy được trong môi trường review này — không có Docker khả dụng.

## Kết luận

D tiếp tục đúng vai trò "sở hữu core + fixture + đối chiếu ứng dụng thật" đã thiết lập từ G9.2: thay đổi kiểu lõi ảnh hưởng toàn hệ thống được thực hiện cẩn thận, không để lọt nhánh `match` nào; phát hiện hai vấn đề vận hành thật (quirk múi giờ của Tedious, JSON nhiều dòng) và xử lý minh bạch, có ghi lại lịch sử thất bại thay vì chỉ báo cáo kết quả cuối. Không có vấn đề cần chặn.
