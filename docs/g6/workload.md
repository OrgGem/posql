# G6 · Mẫu phân trang và dữ liệu mong đợi

**CHG-004 đã ghép.** Các ví dụ là đầu vào và kỳ vọng cho [kế hoạch G6](../g6.md). Đối chiếu [báo cáo theo mã ca](results.md). Trên G5, chỉ dùng TOP hằng để đối chiếu. Giữ một câu SELECT trên mỗi request, database Sales, `customers-v1`, SqlClient 6.1.8, TLS và `Pooling=false`.

## Hai mẫu RPC

Client gửi `sp_executesql` với tham số có tên, kiểu `int`. Với trang đầu, chỉ có `@take`. Bỏ hẳn WHERE để đọc được cả giá trị nhỏ nhất của int32.

```sql
SELECT TOP (@take) Id, Name FROM dbo.Customers ORDER BY Id ASC
```

Trang tiếp theo dùng `@last` bằng Id cuối của trang trước đã xác minh.

```sql
SELECT TOP (@take) Id, Name FROM dbo.Customers
WHERE Id > @last ORDER BY Id ASC
```

Với chiều giảm dần, dùng `ORDER BY Id DESC` ở cả hai mẫu và `Id < @last` từ trang thứ hai. Giữ nguyên chiều và các bộ lọc trong cả lượt duyệt. Không cộng hoặc trừ 1 vào khóa. SQLBatch dùng các giá trị hằng đã kiểm tra trong bộ mẫu. G5 và G6 cùng phải chạy được mẫu đối chiếu có `TOP (256)`. Trang đầu gửi bằng SQLBatch, trang sau dùng RPC với `@last`.

### PLAN-06 · Đầu ra compiler

SQL PG cho trang sau theo chiều tăng, kể cả khi RPC gửi `@last` trước `@take`.

```sql
SELECT customer_id AS "Id", customer_name AS "Name"
FROM ONLY public.customers
WHERE customer_id > $2::integer
ORDER BY customer_id ASC NULLS FIRST LIMIT $1::integer
```

B duyệt TOP trước danh sách cột và WHERE để đánh số tham số theo lần dùng đầu trong T-SQL. Giữ số đó khi in LIMIT ở cuối. Trang đầu bỏ WHERE và chỉ dùng `$1`. Chiều giảm dùng `DESC NULLS LAST`. Các biến thể sau dùng để kiểm tra plan riêng.

| Đầu vào | Kỳ vọng |
|---|---|
| `@last=256, @take=256` theo thứ tự gửi này | Hai vị trí kiểu int4 khác nhau dù giá trị trùng. Thử lại với 256 và 16 để phát hiện đảo vị trí |
| `TOP (@take)` và `WHERE Id > @TAKE` | Một vị trí duy nhất nếu cùng tên tham số. Với 2, nhận Id 3 và 4 |
| `WHERE Id > @last AND Id < @hi` sau TOP tham số | `@take, @last, @hi` lần lượt ở vị trí 1, 2, 3. Với 16, 256, 260 nhận 257–259 |
| `@last=NULL` hoặc `@hi=NULL` trong phép so sánh trên | Không hàng nào thỏa điều kiện, đủ metadata. Client dùng mẫu không WHERE khi bắt đầu |
| `@take=0` | Kết quả rỗng có metadata. Dùng riêng để thử TOP, không cho vòng lặp chọn cỡ 0 |

Chỉ mở rộng lượng TOP sang một tên tham số RPC không trích dẫn trên truy vấn Customers hợp lệ với `ORDER BY Id` duy nhất, chiều ASC mặc định hoặc DESC. Giữ tập biểu thức, bộ lọc và quy tắc alias hiện có. Client phân trang phải lấy Id trong kết quả. Không suy diễn rằng mọi truy vấn TOP đều là tác vụ phân trang.

## PAGE-06 · Bộ chuẩn độc lập

D tạo danh sách kỳ vọng theo công thức bên dưới, độc lập với SQL và kết quả do gateway sinh. C nạp dữ liệu qua kết nối chuẩn bị riêng. Role của gateway chỉ đọc. Khôi phục dữ liệu ban đầu trước mỗi ca và mỗi phép đo.

- Bảng chính có Id 1–2.501. Ba hàng đầu là `(1, NULL, NULL)`, `(2, Huế, 2)`, `(3, Đà Nẵng, 1)` theo [APP-04](../g4/workload.md). Từ Id 4, Name là `customer-` nối số thập phân Id và SortKey bằng Id.
- Đối chiếu từng cặp Id, Name cả giá trị lẫn thứ tự. Mọi trang, kể cả trang rỗng, trả đúng hai cột `Id int NOT NULL`, `Name nvarchar(50) NULL`. Không đưa thêm cột giữ mốc.
- Dùng thêm bảng rỗng, bảng có đúng 256 và 512 hàng, bảng 1.001 hàng và bộ khóa rời rạc `[-2147483648, -7, 0, 4, 9, 2147483647]`. Với cỡ 2, chiều giảm phải nhận lần lượt `[2147483647, 9]`, `[4, 0]`, `[-7, -2147483648]` rồi rỗng. Thử cả chiều tăng.

| Cỡ | Số trang có dữ liệu | Trang đầu tăng dần | Trang cuối tăng dần | Lần đọc rỗng |
|---:|---:|---|---|---:|
| 16 | 157 | 1–16 | 2.497–2.501, 5 hàng | 158 |
| 256 | 10 | 1–256 | 2.305–2.501, 197 hàng | 11 |
| 1.000 | 3 | 1–1.000 | 2.001–2.501, 501 hàng | 4 |

Chạy thêm cỡ 1, 255, 257 và một lượt đổi cỡ 16 → 256 → 1.000 giữa các trang. Tiếp tục đến trang rỗng, kể cả sau trang ngắn. Nếu có N hàng tĩnh và cỡ k cố định dương, cần `ceil(N/k) + 1` request. Với cỡ thay đổi, kiểm từng bước trên phần còn lại của danh sách. Dừng ngay khi có khóa lặp, sai chiều, sai độ dài, vượt N+1 request hoặc lỗi.

### Quy tắc lưu mốc

1. Đọc, so tên, kiểu và từng giá trị, kiểm tra thứ tự, số hàng và kết thúc reader, kể cả kết quả bổ sung bất thường. Chỉ công nhận cả trang sau khi mọi bước thành công.
2. Nếu có hàng, lưu Id của hàng cuối. Nếu rỗng, kết thúc mà không đổi mốc. Mở được phiên mới giữa hai trang thành công và tiếp tục bằng mốc do client giữ.
3. Nếu lỗi giữa trang, bỏ dữ liệu dở và giữ mốc cũ. Dừng lượt duyệt, ghi lỗi, mở phiên mới khi cần. Không tự phát lại. Với hai client song song khác chiều, xác minh độc lập cả hai dãy.

### LIVE-06 · Dữ liệu thay đổi

Trên bảng riêng có Id `[1, 3, 5, 7]`, đọc trang tăng cỡ 2 nhận `[1, 3]`. Kết nối chuẩn bị commit thêm 2 và 4, đổi Name của 5, xóa 7 trước request sau. Trang kế tiếp phải trả `[4, 5]` với tên mới rồi trang rỗng. Id 2 nhỏ hơn mốc 3 đã lưu nên không xuất hiện. Mỗi lần đọc thấy trạng thái đã commit tại thời điểm của truy vấn đó. Không bảo đảm ảnh chụp nhất quán khi thay đổi dữ liệu hoặc khóa giữa các trang.

## REJ-06 · Phạm vi từ chối

- Chỉ nhận giá trị RPC `int` trong 0–1.000 cho TOP. Từ chối NULL, số âm, 1.001, sai kiểu, thiếu, thừa, trùng khai báo hoặc tham số SQLBatch không có bind. Kiểm tra lại giá trị mỗi request, cả sau khi chạy thành công cùng câu SQL.
- Từ chối `TOP (@take+1)`, CAST, tên trích dẫn, PERCENT, WITH TIES, TOP tham số không có thứ tự, sắp theo Name, SortKey hoặc nhiều khóa, alias che Id, LIMIT ALL, OFFSET/FETCH, nhiều statement và câu ngoài phạm vi G5. Giữ trần 8.192 byte SQL, 256 token hữu ích, độ sâu 16 và 32 tham số hiệu lực.
- Với câu và RPC giải mã được nhưng ngoài phạm vi, trả 50001 trước executor. Dùng bộ đếm và executor giả kiểm tra không thực thi. Thử ngay một câu hợp lệ trên cùng phiên. Tách lỗi khung TDS khỏi ca từ chối SQL.
- Giữ hành vi G5 của TOP hằng, kể cả 0 và 1.001. Trên bảng 1.001 hàng, `TOP (1000)` thành công, `TOP (1001)` và câu không TOP gặp giới hạn khi đọc hàng 1.001, trả 50002 và đóng phiên. Không tự cắt kết quả và báo thành công.

Xem [ma trận nghiệm thu và phép đo](acceptance.md) để tra trách nhiệm, điểm dừng và hồ sơ cần nộp.
