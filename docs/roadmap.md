# PoSQL · Từ gateway chỉ đọc đến tương thích ứng dụng SQL Server

**Hướng sản phẩm đã chốt ngày 25-12-2026.** PoSQL là dịch vụ độc lập bằng **Rust** nhận TDS và T‑SQL từ ứng dụng hiện có, dùng PostgreSQL làm nơi lưu trữ. Mục tiêu dài hạn là thay endpoint SQL Server theo phạm vi nghiệp vụ được chứng minh. Cần công bố rõ tính năng đã kiểm, tính năng khác ngữ nghĩa và phần còn thiếu. Chưa có căn cứ công bố tỷ lệ tương thích SQL Server tổng quát.

**02-01-2027 · [G9.10](g9.10.md)**. Bản ghép đọc theo tập khóa, từ khách đến dòng đơn hàng và truy ngược đơn trước. Phân biệt danh sách rỗng, giá trị lặp, NULL và phần bù khi phủ định `Contains`. [Kết quả chức năng và hồi quy](g9.10/results.md) · [Giới hạn driver](g9.10/tds.md). Đường ghi chưa mở. PERF-08 và 207 đường vẫn hoãn, staging mở 0/11.

**01-01-2027 · [G9.9](g9.9.md)**. Bốn luồng Rust đã ghép cây biểu thức có kiểu vào SELECT và WHERE. Mỗi client qua 40/40 lệnh về ngày và số tiền trên `4d7da84`, tăng 36 lượt so với [đối chứng v8](g9.9/acceptance.md). [REG-99 đạt 51/53](g9.9/results.md#hồi-quy). D theo dõi đối chứng G7 với A/C và điều tra chênh p95 ở 10 client. Chỉ đọc trong lab, hoãn PERF-08 và 207 đường, staging mở 0/11.

**31-12-2026 · [G9.8 trong lab](g9.8/results.md)**. Bốn luồng Rust đã ghép ở `71f3c4b`. Ba client đọc đúng 62 nghiệp vụ và 18 quy trình, gồm tải trang cha đủ con, quan hệ tùy chọn và scalar có thứ tự. [Hồi quy đạt 52/53](g9.8/results.md#hồi-quy). REG-98 còn mở ở LOAD-01 mặc định. G9 còn mở theo [ma trận](g9/coverage.md). Chưa chuyển sang ghi ở G10. Hoãn PERF-08 và 207 đường, staging mở 0/11.

**28-12-2026 · [G9.7 trong lab](g9.7/results.md).** Bốn luồng Rust đã ghép trên `226528c`. EF Core, Dapper và Tedious đạt 54 nghiệp vụ, 660 lượt đọc và 12 quy trình. Có thêm 16 CTE riêng trên hai client. REG-97 còn mở do hai bài LOAD-01 vượt ngưỡng p95. Tiếp tục đánh giá [phạm vi ORM và T-SQL còn thiếu](g9/coverage.md) trước khi mở đường ghi G10. Hoãn 207 đường và giữ staging mở 0/11.

**28-12-2026 · [G9.6 trong lab](g9.6/results.md).** Đạt 42 nghiệp vụ đọc, 516 biến thể và 16 CTE. G9 còn mở [các khoảng trống chức năng](g9/coverage.md). Ưu tiên kiểm độ phủ ứng dụng theo luồng đọc và gỡ các truy vấn bị chặn. Chưa mở ghi hoặc staging. [BENCH-96](g9.6/comparisons.md) đã chạy đủ lịch, chưa đạt.

**27-12-2026 · [Kế hoạch G9.6](g9.6.md).** Ưu tiên đọc danh sách nhiều bảng theo trang và theo khóa tiếp nối. [Điều kiện](g9.6/acceptance.md) giữ riêng bằng chứng ứng dụng, số đo và mức tương thích. Các giới hạn chưa có quyết định tiếp tục để mở trước G10.

**27-12-2026 · [G9.5 trong lab](g9.5/results.md).** Đã kiểm 420 ca và 16 lần CTE trên bảy bảng. Mở EXISTS, IN với SELECT, truy vấn vô hướng và CTE không đệ quy. Kiểm mở rộng bằng TOML trên cùng binary. [Các giới hạn đọc](g9.5/acceptance.md#quyết-định-về-ma-trận-g9) cần được xử lý trước khi đóng G9. Tách bằng chứng chức năng khỏi BENCH-95, đối chứng SQL Server và staging.

**26-12-2026 · [G9.4 trong lab](g9.4/results.md).** Đã kiểm 26 nghiệp vụ bằng ba client, gồm JOIN nhiều bảng, tổng hợp và phép tập hợp. [BENCH-94](performance/README.md) giữ mốc theo từng ca. G9.5 tiếp nhận truy vấn lồng và khả năng mở rộng catalog. [Giới hạn](g9.md#lộ-trình-theo-đầu-ra) còn áp dụng. Các phép đọc trong lab chưa chứng minh khả năng thay thế SQL Server cho ứng dụng bất kỳ.

**26-12-2026 · [G9.3 trong lab](g9.3/results.md).** Format 3 đã kiểm 14 nghiệp vụ qua ba client trên 3 bảng, gồm 8 nghiệp vụ mới cho Products. [Giới hạn kiểu và biểu thức](decisions/0009-g93.md#giới-hạn-còn-lại) vẫn mở. G9 cần tiếp tục mở rộng quan hệ và truy vấn trên schema đa bảng. Ghi, thủ tục và công cụ quản trị nằm ở các mốc riêng.

## Ranh giới công nghệ

- **Rust là ngôn ngữ duy nhất cho dịch vụ và mọi crate mới.** Giữ Cargo workspace, Tokio, `sqlparser` và `tokio-postgres`. Catalog, phân giải tên và kiểu, phát SQL, codec TDS, trạng thái phiên, giao dịch, quản lý quyền và pool đều nằm trong tiến trình Rust. Không thêm dịch vụ dịch SQL, runtime .NET, Node.js hay Python vào đường xử lý truy vấn hoặc image.
- Ứng dụng gọi thử là tiến trình độc lập ngoài gateway. C# dùng provider SQL Server của EF Core, Dapper và Microsoft.Data.SqlClient. Tedious dùng Node.js để kiểm thử một triển khai TDS khác. Python hiện có chỉ điều phối lab và kiểm chứng. Không chuyển logic nghiệp vụ gateway sang các công cụ này.
- Không cần ORM bên trong gateway. ORM của ứng dụng sinh câu lệnh theo dialect SQL Server. PoSQL phải hỗ trợ lệnh trên dây, kết quả và hành vi mà ứng dụng quan sát được. Giữ khả năng làm việc với PG tiêu chuẩn và schema có sẵn.

## Chọn thứ tự theo phụ thuộc

| Mốc | Đầu ra cần có | Điều kiện nghiệm thu |
|---|---|---|
| [G9 · Đọc tổng quát](g9.md) | Catalog cấu hình có kiểm chứng, compiler có phân giải tên và kiểu, [phạm vi đọc](g9/coverage.md) và client thật | LINQ tự sinh, Dapper và Tedious qua cùng gateway trên schema có sẵn. Từng nhóm tính năng đi qua đủ giao thức, biên dịch, PG và dựng đối tượng. Ghi riêng độ phủ theo driver |
| G10 · Ghi và giao dịch | DML, transaction từ client và xử lý lỗi có trạng thái | `SaveChanges` và CRUD có khóa sinh tự động, số hàng bị ảnh hưởng, commit, rollback, savepoint, hủy, ngắt và hai phiên xung đột. Đối chiếu trạng thái PG bằng phiên độc lập |
| G11 · Batch, RPC và thủ tục | Mở rộng batch sau phần tối thiểu cần cho SaveChanges. Đăng ký proc trước, xác thực chữ ký, kiểu tham số và quyền | Kiểm ExecuteScalar, ExecuteNonQuery, ExecuteReader, nhiều tập kết quả, OUTPUT param và RETURN. Phân biệt lỗi giữa các câu trong và ngoài giao dịch |
| G12 · Khám phá schema và công cụ | Catalog ảo theo quyền cho INFORMATION_SCHEMA và sys, thủ tục tra metadata theo yêu cầu thực | Một công cụ quản trị được chọn liệt kê đúng schema và `dotnet ef dbcontext scaffold` sinh mô hình đọc được. Mỗi driver bổ sung có bộ thử khởi tạo riêng |
| G12.D · DDL tùy chọn | Quyết định riêng cho migrations sau G10 và metadata cần thiết. Duyệt tập DDL, quyền triển khai, bảng lịch sử và khóa migration | Chạy migration lên, lần hai không đổi, quay lui và phục hồi sau lỗi ở bước giữa trong lab. Nếu chưa nhận phạm vi này, DBA tiếp tục quản lý schema ngoài gateway |
| G13 · Danh tính và pool | Nhiều danh tính SQL, role riêng, phân bổ kết nối theo nhu cầu, reset trạng thái | Ít nhất hai người dùng có quyền khác nhau, phiên TDS nhiều hơn giới hạn kết nối PG, không lộ trạng thái/kết quả chéo role, có hàng chờ và thời hạn hữu hạn |
| G14 · Vận hành | Nhiều bản sao, quan sát theo yêu cầu, giới hạn tài nguyên, nâng cấp và quay lui | Có đầu vào thật đã ẩn danh cho [Q-01/Q-03/Q-04](g4/inputs.md), kiểm theo SLO của ứng dụng và [11 ca staging](g4/acceptance.md) khi được phép. Hiện staging vẫn mở |
| G15 · Chứng nhận theo ứng dụng | Bộ đối chiếu và báo cáo chênh lệch trên SQL Server thật, với phiên bản, cấu hình, client và corpus đã khóa | Tất cả luồng bắt buộc đạt hoặc có quyết định rõ về ngoại lệ. Công bố sai khác, trọng số nghiệp vụ, khả năng quay lui và khoảng chưa thử. Không suy rộng sang ứng dụng khác |

**Việc bắt đầu sớm.** G9 đã cần xử lý khởi tạo driver tối thiểu, quyền tối thiểu, quan sát và bộ khung so sánh. G10 cần role ghi opt-in tách khỏi role đọc trước khi có hệ thống nhiều người dùng. Chỉ phục vụ tập con batch và token đã được quan sát trong SQL mà provider thực sự sinh. DDL và scaffold là hai luồng riêng. Scaffolding đọc schema, còn migration thay đổi schema.

## Các điểm cần chốt trước khi triển khai từng mốc

### G10 · Tính đúng của giao dịch

Đầu việc từ [review G9.2](status.md#đồng-bộ-review-g92) gồm phân biệt lỗi tràn COUNT với lỗi backend chung 50002. Lập ánh xạ cho SQLSTATE `22003` theo ngữ cảnh lệnh và đối chiếu với SQL Server ở G15 trước khi cam kết mã lỗi. Tiếp tục giữ khác biệt collation trong danh sách đối chiếu ứng dụng.

- A giữ trạng thái giao dịch và descriptor 8 byte trên phiên TDS. C ghim một kết nối PG suốt giao dịch. Trước tiên xác nhận `DbTransaction` cục bộ. Xét `TransactionScope` riêng theo cơ chế enlistment và khả năng nâng cấp thành giao dịch phân tán. Giao dịch phân tán và MSDTC ngoài phạm vi.
- B phát DML từ kế hoạch đã phân giải. Kiểm IDENTITY, giá trị mặc định, computed column, token đồng thời và kết quả OUTPUT theo mẫu provider. `RETURNING` có thể dùng cho một số trường hợp. Cần đối chiếu ảnh hàng trước/sau, trigger và thứ tự. Khi mất kết nối trong lúc COMMIT mà chưa biết kết quả, báo trạng thái chưa xác định. Không tự phát lại ghi.
- C xác định tác động của lỗi tới cả transaction, savepoint, XACT_ABORT, trạng thái có thể commit và cách rollback khi client rớt. So READ COMMITTED, REPEATABLE READ và SERIALIZABLE bằng lịch xen kẽ hai phiên. Không suy ra SQL Server locking, RCSI và PG MVCC có cùng hành vi vì trùng tên isolation.
- D kiểm số lỗi, mức độ, trạng thái, số hàng và dữ liệu sau lỗi. Ví dụ `23505` có thể cần 2627 cho constraint hoặc 2601 cho unique index. `23503` thường liên quan 547. `40P01` là deadlock có thể tương ứng 1205. `40001` là lỗi serialization, cần phân loại riêng. `22001` có thể tương ứng 8152 hoặc 2628 tùy cấu hình. Không phát chi tiết PG thô hay mặc định mọi lỗi đều có thể thử lại.

### G11–G13 · Tránh phụ thuộc ngầm

- Thủ tục đăng ký có tên logic, chữ ký, quyền, tác dụng phụ đã duyệt, mẫu đã biên dịch hoặc hàm PG đã xác minh. Giá trị đều qua bind. Batch mặc định autocommit từng câu ngoài giao dịch, xét cả trạng thái phiên. Tránh ghép chuỗi rồi giao nguyên batch cho PG. Dịch thân proc có cursor, TRY/CATCH, IF/WHILE là dự án riêng chỉ mở theo nhu cầu.
- Catalog ảo phản ánh đúng đối tượng được phép nhìn thấy. Quan sát bằng client tự quản trong lab. Mỗi tuyên bố hỗ trợ SSMS, DBeaver, JDBC, ODBC hay driver khác phải gắn với phiên bản và tác vụ cụ thể. Không tuyên bố tương thích công cụ chỉ từ việc đăng nhập thành công.
- Phân biệt reset do pool client với pool PG. Ghim backend cho giao dịch, cursor hoặc trạng thái chưa thể phục dựng. Dọn transaction, role, thiết lập session, dữ liệu tạm và cache trước khi trả kết nối. Nếu không chứng minh được trạng thái sạch thì bỏ kết nối. MARS tiếp tục tắt. TVP, Windows Auth và AD cần trường hợp sử dụng riêng.

### G14–G15 · Đo đúng thứ cần thay thế

Một phiên TCP đã gắn với tiến trình nhận nó. Cân bằng tại lúc kết nối và rút phiên khi nâng cấp. Chuyển phiên đang có transaction sang replica khác không được giải quyết chỉ bằng kho trạng thái bên ngoài. Khi mất tiến trình, client cần xác lập phiên mới và xử lý giao dịch dở theo hợp đồng.

D xây cấu trúc đối chiếu từ G9. Ghi lệnh khởi tạo, kiểu bind, dữ liệu đầu vào tổng hợp, kết quả theo đa tập hoặc theo thứ tự, metadata, token, lỗi và thay đổi trạng thái. Đối chiếu trên hai bộ dữ liệu tương đương và độc lập khi có SQL Server được cấp phép. Hiện không tải MSSQL. Với đường ghi, kiểm cả tác động sau commit/rollback, không phát lại lên dữ liệu vận hành.

## Cách điều phối

Giữ G7 làm mốc lab. G8.1 giữ kiểm thử chức năng và hai sửa lỗi quan sát, hoãn 207 đường. [G9](g9.md) đã có bộ đầu vào và kết quả mốc đọc đầu tiên. Không dùng lịch đo dài của G8.1 làm điều kiện để phân tích G9. Đặt lại dự toán sau khi chạy được lát cắt LINQ đầu tiên trên ba đường client và biết số dạng SQL, kiểu và tùy chọn còn thiếu.
