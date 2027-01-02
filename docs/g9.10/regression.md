# G9.10 · Xử lý hai bước hồi quy còn mở

[Giới hạn kế hoạch và review](../g9.10.md#giới-hạn-kế-hoạch-và-review) · [Hồ sơ G9.9](../g9.9/results.md#hồi-quy) · [53 bước gốc](../evidence/g9/4d7da84/regression/checks.json)

**G9.9 giữ nguyên 51/53 ở `4d7da84`.** Mục tiêu của G9.10 là tìm nguyên nhân, sửa đúng tầng khi có bằng chứng và nghiệm thu lại trên một SHA sạch. D chuẩn bị hai ca tái hiện từ S0 song song với lộ trình ORM. Không dùng kết quả thời gian để chặn việc ghép chức năng ở các bước trung gian. Hai bước này vẫn bắt buộc khi chốt toàn mốc. Hoãn PERF-08, `screen` và 207 đường. Staging mở 0/11.

## Bước quick · Đối chứng G7

**Điểm dừng.** [Lịch thực tế](../evidence/g9/4d7da84/regression/quick/manifest.json) chạy `sales-v2` trên tập một triệu đơn. Bước 19 dùng ứng viên (nhãn `g8`), bước 20 dùng binary G7 [`f31d5a7`](https://github.com/OrgGem/posql/commit/f31d5a7104647da5bb353f3414889f4907f4f028), cùng trang đầu 256 hàng, 10 client. Cả hai lần đều dừng sau 19/32. [Lần đầu](../evidence/g9/4d7da84/g9.9/retries/quick-1/error.json) SqlClient trả 50002 khi làm nóng. [Lần sau](../evidence/g9/4d7da84/g9.9/retries/quick-2/observer-error.json) trong lúc đo chỉ còn 8/10 phiên PG, cả 8 có TLS. Chưa biết hai lần có cùng nguyên nhân hay không.

1. **D tái hiện.** Chạy tách biệt, giữ nguyên binary G7, thứ tự cặp 19–20, dữ liệu, thống kê PG, mã băm bốn trang và client. Đo riêng cặp này trong lab để chẩn đoán. Ghi cùng đồng hồ đơn điệu các mốc READY, GO, WARMED, MEASURE, FINISHED, DUMP và lỗi đầu tiên theo worker. Trong [G8.cs](../../tests/clients/dotnet/G8.cs), `finally` đóng mọi kết nối nếu một tác vụ lỗi. Mất PID có thể là hậu quả của việc đóng phiên. Phải thu trạng thái trước khi hủy tiến trình thử.
2. **A phân biệt lỗi.** Thu stderr đã lọc và bộ đếm trước, trong và ngay khi lỗi từ endpoint loopback. [G7](https://github.com/OrgGem/posql/blob/f31d5a7104647da5bb353f3414889f4907f4f028/crates/posql-server/src/stream.rs) ghi `pg=error` khi executor thất bại và trả 50002. Nhánh hết hạn phản hồi 10 giây đi qua `pg_cancel_sent` với `cause=timeout`. Ghép session/request với `queries_failed`, `cancellations`, `cancel_send_failures` và `sessions_active`. Không đòi bộ đếm mới chỉ có ở ứng viên. Bổ sung test phân biệt lỗi PG, client đóng và quá hạn, giữ đúng token cuối và dọn hết phiên.
3. **B/C kiểm PG.** B đối chiếu SQL, kiểu và thứ tự bind của `Sales.First` trước khi so kế hoạch. C theo dõi đúng tập PID đã ghi sau READY, TLS, backend_start, thời điểm bắt đầu truy vấn, wait event, mã lỗi PG và chặn khóa. Tách parallel worker khỏi số phiên. Kiểm giới hạn PG 5 giây của [G7](https://github.com/OrgGem/posql/blob/f31d5a7104647da5bb353f3414889f4907f4f028/crates/posql-postgres/src/lib.rs), quota CPU và thời gian bị hạn chế CPU. G7 có Sort trên bốn trang, ứng viên đã bỏ Sort. Chỉ kết luận quá hạn nếu có lỗi và chuỗi thời gian khớp.
4. **Sửa theo bằng chứng.** Nếu lỗi do quan sát, D sửa thứ tự thu bằng chứng và thêm ca giả lập mất PID thật, đổi PID nhưng vẫn đủ 10, thiếu TLS và worker phát sinh. Tất cả sai lệch phiên thật phải bị phát hiện. Nếu có lỗi gateway hiện hành, A/C sửa trong Rust kèm test tái hiện. Nếu chính G7 hết hạn trên lab hợp lệ, D giữ bước mở và ghi yêu cầu môi trường để tái lập. Không vá G7, thay đối chứng, bỏ kiểm PID, nới timeout hay thêm index riêng.

**Điều kiện đạt.** Chạy nguyên [`g8_load.py quick`](../../tests/g8_load.py) theo [lệnh gốc](../../tests/g81_checks.py), làm nóng 1 giây và đo 2 giây. Cần đủ 32/32 đúng thứ tự trong một lần, `passed=true`, `scored=false`, không lỗi, không từ chối. Kiểm số yêu cầu, số hàng, PID và TLS ở từng bước. Sau mỗi bước còn 0 phiên và 0 khóa trong tối đa 5 giây. Giữ riêng `g8-quick` là bài đăng nhập và sắp xếp.

## Bước default · LOAD-01

[Ở 10 client, lượt thứ ba](../evidence/g9/4d7da84/regression/legacy/load-default.json), p95 nhỏ là 17,872 ms qua gateway và 6,108 ms trực tiếp, chênh **11,764 ms**. [CI](../evidence/g9/4d7da84/regression/legacy/load-ci.json) đạt 9/9, chênh tối đa 4,836 ms. [Lượt chẩn đoán](../evidence/g9/4d7da84/g9.9/diagnosis99.json) không lặp lại đỉnh này. Đường trực tiếp dùng Rust `pg_load`, qua TDS dùng SqlClient. Phép trừ đo hai đường trọn vẹn, gồm cả driver.

| Chủ trì | Cách khoanh vùng và điều kiện sửa |
|---|---|
| B | Giữ test [SQL đối chứng](../../tests/g81_sql.py). [Load.cs](../../tests/clients/dotnet/Load.cs) xen kẽ `SELECT 1 AS [Value]` và 256 hàng Customers. Profile tĩnh `customers-v1` đưa câu nhỏ về `Source::NoTable`. Khẳng định đúng SQL, nhãn, kiểu và nguồn, không quy lỗi cho compiler catalog. |
| C | [Executor](../../crates/posql-postgres/src/lib.rs) truyền `relations=None` cho câu nhỏ, bỏ giao dịch khóa bảng. [Prepared::select](../../crates/posql-postgres/src/prepared.rs) chỉ giữ SELECT có quan hệ đã xác minh, nên mỗi câu nhỏ gọi `prepare_typed`. Đếm số lần chuẩn bị, trúng cache, thời gian chuẩn bị, nhận hàng đầu và kết thúc theo từng cỡ. Với câu lớn, đo thêm khóa và kiểm catalog. |
| A | Đo giải mã, thời gian đợi hàng, mã hóa, ghi và flush theo phiên. Đối chiếu độ trễ với truy vấn lớn trước đó, CPU bị hạn chế và số sự kiện log bị mất. Không cộng các p95 hoặc suy nguyên nhân từ một mẫu. |
| D | So binary G9.9 với ứng viên bằng cùng client, fixture và cặp truy vấn ở 10 client. Tách mẫu làm nóng. Chỉ dùng một lượt có đo theo tầng cho mỗi phương án đã ghi trước, không tính điểm. Giữ S0, thử nghiệm và lần chấm cuối riêng. |

**Phương án Rust có điều kiện.** Nếu đo xác nhận chi phí chuẩn bị lặp, C và B ghi ADR trước khi thử một ô statement riêng cho `NoTable` tĩnh trên từng kết nối PG. Giới hạn SQL 8 KiB, khóa theo nguồn, phiên bản mapping, SQL phát ra và kiểu tham số. Cấm giữ giá trị, hàng hoặc quyền. Không nhận diện chuỗi truy vấn của bộ đo. Kiểm lần đầu trượt, lặp trúng, thay alias hoặc kiểu trượt, giá trị bind mới trả đúng dữ liệu, lỗi và hủy bỏ cache. Đảm bảo không đẩy SELECT bảng khỏi cache và không đổi số lần chuẩn bị của [G7](../../tests/g7_load.py). Chỉ giữ thay đổi khi có bằng chứng giảm chuẩn bị và không sai dữ liệu, quyền hoặc vòng đời. Nếu nguyên nhân ở tầng khác, sửa tầng đó cùng test phân biệt.

**Điều kiện đạt.** Giữ [LOAD-01](../../tests/load.py) chạy CI trước (3 giây làm nóng, 8 giây đo), mặc định sau (1 và 4 giây). Mỗi cấu hình chạy 3 lượt ở từng mức 1/5/10 client, giữ thứ tự đảo chiều gốc. Cần **9/9 từng cấu hình** có p95 nhỏ qua gateway trừ trực tiếp ≤ 10 ms, đúng dữ liệu, cả hai cỡ có mẫu, đúng số phiên đỉnh và 0 phiên còn lại. Không thay mặc định bằng CI.

## Lịch chạy và bàn giao

- **S0** khóa SHA, hash binary và client, version PostgreSQL 17.12, cấu hình, CPU, RAM và dung lượng. D lưu trạng thái trước, giữa và sau lượt đo. **Trước S6** A/B/C giao test tái hiện, đối chứng và quyết định sửa hoặc giữ mở. Chỉ lưu dấu thời gian, số liệu và mã lỗi đã lọc, không lưu SQL của ứng dụng, bind hoặc bí mật.
- **S6** D chạy [53 bước](regression.py) trên một SHA sạch. Tách các bước nhạy thời gian, gồm `g8-lab`, `quick` và hai LOAD-01 khỏi build và lab khác. Mỗi cấu hình chấm một lần. Nếu có lỗi hạ tầng đã chứng minh làm mất hiệu lực phép thử, giữ bằng chứng và lý do rồi chạy lại tối đa một lần trên cùng SHA. Lỗi ngưỡng, mất phiên hay 50002 là kết quả cần điều tra. Khi đổi mã hoặc fixture, dùng ứng viên mới và chạy lại đầy đủ.
- **Bàn giao** D lưu lịch sử từng lần, hash log đã lọc, lịch, từng mẫu, số phiên và khóa sau cùng. Chạy tiếp các bước độc lập khi một bước hỏng, giữ nguyên mã lỗi. Bộ kiểm ngoại tuyến phải bác lịch bị cắt, đổi binary G7, thiếu lần trượt, lấy CI thay mặc định và tráo mẫu. Chỉ niêm phong khi đạt 53/53 cùng mọi tiêu chí chức năng của mốc. Không ghi đè hồ sơ lịch sử.

## Lần đầu trên fa4b6f2

[Phân tích trên ứng viên](results.md#hồi-quy) · [Hồ sơ 53 bước](../evidence/g9/fa4b6f2/regression/checks.json). Giữ kết quả G9.9 nguyên trạng. G9.10 đã qua `quick` đủ 32 bước trên cùng SHA. Lần phát triển quan sát trực tiếp timeout PG thuộc phiên G7. LOAD-01 mặc định đạt 9/9. CI trượt một lần ở 10 client. Tổng 51/53 còn mở cả CI và BACK-05. Không dùng kết quả phát triển để suy nguyên nhân của các lần dừng trước đó. Xem [runbook](runbook.md#giữ-kết-quả-khi-một-bước-lỗi) về cách giữ kết quả khi ca BACK-05 vượt hạn.

## Lượt khắc phục sau review · 02-01-2027

1. Giữ hồ sơ 51/53 của `fa4b6f2`. Trong phép đo riêng từng bước BACK-05, probe SqlClient `capacity` mất 8.009,692 ms trong tổng 9.117,431 ms. Gateway đã đóng cổng. Từ đây yêu cầu đúng `ECONNREFUSED` trên TCP sau SIGTERM và 503. Kết nối được rồi bị từ chối, lỗi mạng khác và timeout đều trượt. Giữ SqlClient thực trên phiên cũ và khi đọc lại 256 hàng từ G4. Theo dõi tám mốc tới khi còn 0 phiên PG, giữ hạn 10 giây. Dừng `--prepare` trước `g5-lab`, chạy `--resume` khi lab đã tách khỏi mọi build và bộ ứng dụng. Nếu trượt, tiếp tục các bước độc lập và giữ lượt lỗi.
2. Trước khi chấm, chạy [chẩn đoán riêng](cache.py) đúng một cặp Release `fa4b6f2` rồi ứng viên trên cùng client và dữ liệu. Giữ môi trường PG của LOAD-01. 10 client, bỏ 3 giây làm nóng, đo 8 giây, đối chiếu số lần chuẩn bị và tái sử dụng theo cỡ, độ trễ từng tầng, CPU và số phiên. Dùng chẩn đoán để quyết định giữ hay bỏ ô statement riêng. Lượt này không tính vào 9/9 của CI hoặc mặc định.
3. Trên ứng viên mới, chạy lại toàn bộ 53 bước và các luồng ứng dụng. Giữ ngưỡng, lịch, binary đối chứng và dữ liệu gốc của hai cấu hình LOAD-01. Chỉ niêm phong khi đủ bước trên cùng SHA.

**[Kết quả trên `e5f193e`](results.md#sau-review).** BACK-05 và cả hai cấu hình LOAD-01 đã qua. REG-910 đạt 52/53. Giữ mở `quick` do đối chứng G7 dừng ở lượt 24. Lần chẩn đoán riêng không thay đổi điểm.
