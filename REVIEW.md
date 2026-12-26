<!-- posql-review: source-branch=g94/a-tds reviewed-commit=e63791cd0ac6fc1591132af626c318b9cddac3b6 updated=2026-12-26T20:00:00Z -->
# Review: `g94/a-tds`

**Commit đã review:** `e63791c` · **So với:** `plan/g9.4` (`d29c78c`, nhánh cha thực sự)

## Lưu ý về cách G9.4 tổ chức nhánh

Cross-merge liên tục giữa bốn luồng (xem review `g94/b-compiler`). Review này tập trung vào commit A sở hữu (tiền tố `A94.x`, file `posql-tds`/`posql-server`): `d8429ba`, `ee06cb8`, `cf2e7b7`, `6fbc462`, `e3bc703`, `0524c70`, `8b10467`, `ab41607`, `e763725`, `96bd15a`.

## Code flow phần A sở hữu

```
SQLBatch/RPC format 4 ──> posql-tds (không đổi codec kiểu, kế thừa nguyên từ G9.3)
    ▼ posql-server::typed_rpc — phát hiện QueryPlan có catalog.relation.is_some() (JOIN
      nhiều nguồn/GROUP BY/SET), vẫn đi qua cùng một đường mã hóa COLMETADATA/ROW/DONE
      hiện có — A94.3 chỉ thêm test xác nhận đường cũ xử lý đúng các trường hợp mới
      (SET chỉ có 1 slot tham số dùng chung hai nhánh, NULL-mở rộng đúng cột, NOCOUNT
      không ảnh hưởng số slot/kiểu bind)
    ▼ A94.4 reload.py/overlap92.py — mở rộng kịch bản LIVE-94: từ chối đổi đồ thị FK,
      đảo PK ghép khi đang có SIGHUP, giữ phiên đang đọc JOIN nguyên vẹn qua một lần
      công bố catalog mới (kế thừa đúng cơ chế epoch/generation từ G9.2/G9.3)
```

## Test có giá trị cao nhất: wire-byte độc lập cho SQLBatch dạng SET/JOIN

`e3bc703` (`typed_rpc/relational.rs`, mới) viết test tay từng byte COLMETADATA/ROW/DONE cho một câu `UNION ALL` hai nhánh dùng chung một slot tham số `@n`, xen kẽ với các lệnh `SET NOCOUNT ON/OFF` để xác nhận trạng thái NOCOUNT không ảnh hưởng số lượng/kiểu bind kỳ vọng. Phần kiểm từ chối đi kèm đáng chú ý vì bao phủ đúng các lỗi tinh vi dễ xảy ra khi hai nhánh SET chia sẻ tên tham số: thiếu bind, thừa bind, khai báo trùng tên `@n`, đổi kiểu khai báo (`bigint` thay vì `int`), và **hai nhánh lọc theo cột khác nhau** (`p.Id<=@n` → `p.Amount<=@n`) — tất cả đều phải bị chặn ở 50001 trước khi chạm PG, executor giả (`Executor`) sẽ `panic!` nếu bị gọi sai số lần.

## Điểm đáng chú ý

- A không cần sửa codec TDS (`scalar.rs`, `response.rs`) cho G9.4 — toàn bộ 10 kiểu wire đã đủ từ G9.3, và các kiểu tổng hợp mới (SUM/AVG/COUNT/MIN/MAX) chỉ tái sử dụng `Kind` đã có (Int/BigInt/Decimal) qua `OutputOrigin::Computed`. Đây là tín hiệu tốt cho thiết kế phân lớp: mở rộng ngữ nghĩa truy vấn (B/C) không kéo theo thay đổi giao thức dây (A).
- `cf2e7b7` thêm đo thời gian thiết lập phiên (`setup_us`, `tds_tls_us`) tách khỏi thời gian lệnh — hạ tầng cần thiết cho BENCH-94 (xem review `g94/d-integration`), kèm test byte độc lập cho DECIMAL(38,x) ở cả hai dấu và giá trị tối đa `10^38-1`, tính tay không qua codec (ghi chú rõ "not a codec round trip" — tránh bẫy kiểm thử tự xác nhận chính nó).
- `8b10467` mở rộng đúng kịch bản LIVE-94 mà ADR 0010 yêu cầu: "đổi format hay đồ thị cần restart" — reload.py giờ có ca từ chối đổi cạnh FK hoặc đảo PK ghép qua SIGHUP (chỉ chấp nhận thay đổi tương thích cùng format như G9.2/G9.3), không mở đường tắt nào cho phép đổi cấu trúc quan hệ khi đang chạy.

## Đã chạy kiểm để xác minh

`docs/streams/a-tds.md` tự báo cáo "52 test TDS và 53 test máy chủ" (`cargo test -p posql-tds -p posql-server`). Đã xác minh độc lập trên bản ghép `g94/integration`: `cargo test -p posql-tds` đạt **52/52**, `cargo test -p posql-server` đạt **53/53 (3 ignored)** — khớp chính xác. Không build được `-p posql-server` đứng một mình (phụ thuộc `RelationPlan`/`compile_catalog_typed` mở rộng qua cross-merge). `cargo clippy --all-targets --features catalog-lab -- -D warnings` sạch trên bản ghép.

## Kết luận

Phần việc A cho G9.4 chủ yếu là kiểm chứng và mở rộng test cho đường giao thức đã ổn định từ G9.2/G9.3, không cần thay đổi codec — đúng với thiết kế phân lớp đã chứng minh qua ba mốc liên tiếp. Test wire-byte độc lập cho SQLBatch dạng SET/JOIN mới là phần đóng góp giá trị nhất, bao phủ đúng các lỗi tinh vi khi nhiều nhánh chia sẻ tham số. Không có vấn đề cần chặn.
