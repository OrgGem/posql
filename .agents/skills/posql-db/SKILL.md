---
name: posql-db
description: Develop and test PostgreSQL and Microsoft SQL Server queries, schemas, migrations, transactions and cross-database behavior in posql. Dùng cho PostgreSQL, MSSQL và T-SQL.
---

# PostgreSQL và Microsoft SQL Server

Làm việc từ thư mục gốc của posql. Xác định yêu cầu chung và ghi rõ hành vi nào chỉ áp dụng cho từng hệ. Đọc cấu trúc hiện có trước khi đề xuất thư viện hoặc migration.

## Kiểm thử cục bộ

Chạy `bash .agents/skills/posql-db/scripts/check.sh pg` cho PostgreSQL 17.
Chạy `bash .agents/skills/posql-db/scripts/check.sh ms` cho SQL Server 2022 Developer khi người dùng đã chấp nhận [EULA của Microsoft](https://go.microsoft.com/fwlink/?linkid=857698) và đặt ACCEPT_EULA=Y. Dùng `all` để chạy cả hai. Dùng `pull` để cập nhật hai image.

Mỗi lần chạy tạo container tách mạng, mật khẩu ngẫu nhiên, bảng tạm và tự dọn. Lệnh dùng Docker socket cục bộ trên Linux. Chỉ dùng tùy chọn tin cậy chứng chỉ của sqlcmd trong container kiểm thử này. Không sử dụng thông tin đăng nhập thật. Nếu thiếu quyền mạng, báo rõ hệ nào chưa chạy. Kiểm tra cú pháp riêng không thay thế chạy SQL.

## Thiết kế và kiểm chứng

- Dùng truy vấn tham số hóa. Phân biệt tham số dữ liệu và tên đối tượng. Kiểm tra schema, quyền tối thiểu và khả năng chạy lại migration trên cơ sở dữ liệu thử.
- Đối chiếu identity, RETURNING và OUTPUT, boolean và bit, UTF-8 và nvarchar, timestamptz và datetimeoffset. Chọn precision và scale tường minh cho số tiền.
- Kiểm tra NULL, collation, múi giờ, thứ tự khi phân trang và ràng buộc duy nhất. Với giao dịch đồng thời, kiểm tra isolation, khóa và rollback trên từng hệ.
- Bổ sung ca kiểm thử cho thay đổi thực tế ở cả hai phương ngữ. Dùng RAISE EXCEPTION hoặc THROW khi kết quả sai. So sánh kết quả theo cùng dữ liệu đầu vào và báo riêng từng hệ. Các bài kiểm thử sẵn có chỉ xác nhận CRUD và rollback cơ bản.
