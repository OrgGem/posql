<!-- posql-review: source-branch=plan/g9 reviewed-commit=2898cf460c34bd3f3f0a82f7a1aa6c055c4bfd6a updated=2026-12-26T03:59:38Z -->
# Review: `plan/g9`

**Commit đã review:** `2898cf4` · **So với:** `review/g8.1-performance` (nhánh cha thực sự)

## Phạm vi thay đổi

Branch này không sửa code Rust (`crates/`) hay file `Cargo.*`. Nội dung thực chất (bỏ qua `docs/evidence/**` là dữ liệu đo tự sinh) gồm:

1. **Tài liệu kế hoạch G9**: `docs/g9.md`, `docs/g9/{baseline,coverage,tds}.md`, `docs/roadmap.md` — đặt mục tiêu "đọc một bảng PostgreSQL qua TDS với catalog có thể cấu hình", nối tiếp đúng hướng mà review trước đã đề xuất (thay ánh xạ tĩnh bằng catalog động).
2. **Hai bộ test client ORM mới** dưới `tests/clients/orm/`:
   - `efcore/` — project .NET mới (`PoSQL.Orm.csproj`, `Program.cs`) dùng Entity Framework Core để tạo truy vấn LINQ thật, không viết tay SQL. Đây là bước kiểm chứng tương thích ORM nghiêm túc hơn so với trước (trước giờ toàn test dùng SQL viết tay khớp đúng mẫu compiler hỗ trợ).
   - `tedious/` — client Node.js dùng driver `tedious` (không phải `Microsoft.Data.SqlClient`), gồm `probe.mjs`. Đây là lần đầu dự án test với driver TDS khác ngoài SqlClient.
   - `run.py` — bộ điều phối chạy cả hai client.
3. Sửa nhỏ không liên quan tới logic: `tests/g81_lab.py`, `tests/g81_verify.py`, `tests/g8_load.py`.

## Nhận xét code flow / tính năng

- Đây là nhánh **chuẩn bị hạ tầng kiểm thử** trước khi viết code G9 thật — hợp lý vì muốn có baseline đo được "0/5 LINQ pass" trước khi bắt đầu (số này sau đó xuất hiện đúng trong `docs/g9/results.md` ở nhánh `g91/integration`: "Nếu phát lại đúng bộ 5 câu LINQ của G9.0, kết quả tăng từ 0/5 lên 3/5").
- `efcore/Program.cs` dùng EF Core LINQ thật (không phải SQL viết tay) — đây là phép thử trung thực hơn nhiều so với các test trước, vì SQL do EF sinh ra có hình dạng (shape) mà compiler không kiểm soát được trước.
- Việc thêm `tedious` (driver Node.js) là bước đúng hướng để lấp khoảng trống "chưa kiểm chứng JDBC/ODBC/driver khác" đã nêu trong review tổng quan trước đó.

## Rủi ro / góp ý

- Không có rủi ro về code sản phẩm vì không đụng tới `crates/`.
- `tests/clients/orm/tedious/package-lock.json` (883 dòng) — nên xác nhận khóa phiên bản `tedious` được ghim rõ ràng (không dùng range mở) để test lặp lại được; chưa kiểm tra nội dung chi tiết file này.
- Góp ý nhỏ: `docs/roadmap.md` mới thêm nên được đối chiếu lại định kỳ với tiến độ thật trên `g91/integration` để tránh hai tài liệu kế hoạch (`g9.md` cũ và `roadmap.md` mới) lệch nhau.

**Kết luận:** An toàn, là bước chuẩn bị hợp lý cho G9. Không chặn gì.
