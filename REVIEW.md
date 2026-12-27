<!-- posql-review: source-branch=g95/a-tds reviewed-commit=2510ca10f818221ef5bc834d0ac5c7613de9bfd0 updated=2026-12-27T19:00:00Z -->
# Review: `g95/a-tds`

**Commit đã review:** `2510ca1` · **So với:** `plan/g9.5` (`7ad398f`, nhánh cha thực sự)

## Lưu ý về cách G9.5 tổ chức nhánh

Cross-merge liên tục giữa bốn luồng. Review này tập trung vào commit A thực sự sở hữu (tiền tố `A95.x`): `347bf36` (S1 — opt-in format 5), `df89954` (S1 — reload), `aa94a4e`/`8e2cd6d`/`48fa71a` (S2 — RPC/budget), `8d96af0`/`b0a80eb` (S3 — reload/schema/CTE), `cbb22f1` (S2-3 — byte-exact RPC/SQLBatch), `ffe3252`/`6c5e0a6` (S4 — scalar/CTE boundaries, extension), `9dd914f` (rollback), `2510ca1` (hand-off).

## Code flow phần A sở hữu

```
SQLBatch/RPC format 5 ──> posql-tds (codec kiểu không đổi, kế thừa nguyên từ G9.3/G9.4 —
    đúng xu hướng đã thấy ở G9.4: mở ngữ nghĩa truy vấn không kéo theo thay đổi giao thức dây)
    ▼ posql-server::typed_rpc/scoped.rs (mới) — Executor giả kiểm `spec.scoped.is_some() &&
      spec.join.is_none() && spec.relation.is_none()` cho cả 8 dạng R27-R34, xác nhận ba biến
      thể kế hoạch (join/relation/scoped) không bao giờ lẫn nhau ở tầng thực thi — khớp đúng
      bất biến mà B/C đã kiểm ở tầng compile/verify
    ▼ byte-exact test cho COLMETADATA/ROW/DONE của cả EXISTS, NOT EXISTS, IN, EXISTS lồng,
      scalar COUNT, scalar MAX — bao gồm cả R33/R34 dùng bảng Shipments (mở rộng catalog)
    ▼ A95.3 — mở rộng kịch bản reload: chuyển 6→7 bảng, đảo chiều JOIN, đổi tên ánh xạ vật lý,
      tất cả đều yêu cầu khởi động lại (không hot-reload đồ thị), đúng ADR 0011
```

## Test có giá trị cao nhất: wire-byte độc lập cho cả 8 dạng truy vấn mới

`cbb22f1` (`typed_rpc/scoped.rs`, mới) viết tay toàn bộ 8 câu T-SQL R27-R34 (EXISTS, NOT EXISTS, IN với subquery, EXISTS lồng 2 tầng, scalar COUNT, scalar MAX, cả hai dùng bảng Shipments mới) và xác nhận byte COLMETADATA/ROW/DONE khớp chính xác với một bộ mã hóa độc lập viết tay trong test (không tái dùng hàm mã hóa sản phẩm) — đúng nguyên tắc "oracle độc lập" đã dùng xuyên suốt từ G9.3. Executor giả còn khẳng định tường minh rằng kế hoạch thuộc đúng một trong ba route (`scoped`/`join`/`relation`), không bao giờ hai route cùng khác `None`.

## Điểm đáng chú ý

- A không cần sửa codec TDS cho G9.5 (giống nhận xét ở review G9.4) — cả 8 nghiệp vụ mới chỉ trả về `int`/`int?`, không có kiểu mới nào ở tầng dây. Toàn bộ độ phức tạp mới nằm ở B (phân giải cây)/C (xác minh), đúng với thiết kế phân lớp đã chứng minh ổn định qua ba mốc liên tiếp.
- `ffe3252`/`stream95.py` kiểm cả tình huống thực tế qua TLS: hủy một phiên đang đọc kết quả scalar/CTE dở dang, cô lập phiên khác (peer isolation) không bị ảnh hưởng, và ATTENTION giữa lúc PG đang thực thi một subquery lồng — mở rộng đúng bài kiểm vòng đời phiên đã có từ G9.2 sang cấu trúc truy vấn mới, không viết lại từ đầu.

## Đã chạy kiểm để xác minh

Trên bản ghép `g95/integration`: `cargo test -p posql-tds` đạt **54/54**, `cargo test -p posql-server` đạt **56/56 (3 ignored)**. Không build độc lập được (phụ thuộc `ScopedPlan` của D và `compile_catalog_typed` mở rộng của B/C qua cross-merge). `cargo clippy --all-targets --features catalog-lab -- -D warnings` sạch trên bản ghép.

## Kết luận

Phần việc A cho G9.5 tiếp tục đúng vai trò kiểm chứng và mở rộng test cho đường giao thức đã ổn định, không cần đổi codec. Test wire-byte độc lập cho toàn bộ 8 dạng truy vấn mới, cộng xác nhận tường minh ba route kế hoạch không bao giờ lẫn nhau ở tầng thực thi, là phần đóng góp giá trị nhất. Không có vấn đề cần chặn.
