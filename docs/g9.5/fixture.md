# G9.5 · Dữ liệu giao hàng và kết quả tham chiếu trên PostgreSQL

[Giới hạn kế hoạch và review](../g9.5.md#giới-hạn-kế-hoạch-và-review) · [32 bộ tham số và kết quả](cases.json) · [SQL do EF Core sinh](linq.md) · [Đối chiếu độc lập](recheck.py)

## Bảng thứ bảy

Giữ nguyên [sáu bảng G9.4](../g9.4/fixture.md), quyền đọc và các ID của [format 4](../../crates/posql-catalog/src/lab-v4.toml). Trong cấu hình format 5, thêm [bảng 70 và FK](shipment.toml), tên logic `dbo.Shipments`, tên vật lý `public.shipments`, quyền `select`. Cả ba cột dùng `int` trên TDS và `int4` trên PG. Cột ngày là số thứ tự ngày trong dữ liệu mẫu.

| ID | Tên logic | Cột PG | Cho phép NULL | Ràng buộc |
|---|---|---|---|---|
| 701 | Id | shipment_id | Không | PK |
| 702 | OrderId | order_id | Không | FK từ `[70,702]` đến `[40,401]` |
| 703 | DeliveredDay | delivered_day | Có | NULL khi chưa giao |

Dựng bằng tài khoản quản trị của lab sau khi đã nạp Orders. Chỉ cấp SELECT cho vai trò đọc.

```sql
CREATE TABLE public.shipments (
    shipment_id int4 PRIMARY KEY,
    order_id int4 NOT NULL REFERENCES public.orders(order_id),
    delivered_day int4
);
INSERT INTO public.shipments VALUES
    (201,101,5),(202,101,NULL),(203,102,NULL),(204,104,9),(205,106,4);
GRANT SELECT ON public.shipments TO posql_reader;
```

Đơn 101 có hai đợt giao, chỉ một đợt có ngày. Đơn 102 có đợt giao chưa biết ngày. Đơn 103 và 105 chưa có đợt giao. Đơn 104 đã giao dù chưa có chi tiết đơn hàng. Dữ liệu này phân biệt đơn không có dòng con với nhóm có dòng nhưng mọi giá trị đều NULL.

Khi chạy đủ 420 ca qua TDS, giữ hai database theo [quy tắc G9.4](../g9.4/fixture.md#cách-dựng-và-kiểm-độc-lập). Cả hai có đủ bảy bảng. R01–R03 vẫn dùng tập 3 khách với Shipments rỗng. R04–R34 dùng tập 9 khách với đủ 5 đợt giao. Việc kiểm 32 ca mới dưới đây chỉ cần tập thứ hai.

## Tái hiện phép đối chiếu

Từ gốc repo, với Python 3.10 trở lên, Docker cục bộ và image `postgres:17-bookworm` có sẵn, chạy

```bash
python3 -B docs/g9.5/recheck.py
```

Script dùng `--pull=never --network=none`, không công bố cổng và tự dọn container trong `finally`. Script kiểm SHA-256 của năm tệp dữ liệu, dựng [fixture G9.4](../../tests/clients/orm/fixture94.py) và kiểm hàng của Shipments. Các phép đọc chạy trong giao dịch chỉ đọc với `SET LOCAL ROLE posql_reader`, `search_path=pg_catalog,public` và `PREPARE q(int)`. Từng giá trị `n` được lấy từ danh sách hằng độc lập rồi so với JSON. Kết quả được so theo thứ tự, vị trí, giá trị và số lần xuất hiện của từng hàng, giữ riêng 0 và NULL. Mọi truy vấn sắp theo khóa duy nhất tăng dần.

### Kết quả PG ngày 26-12-2026

PostgreSQL 17.12 trả đúng **32/32 ca, 65 hàng, 9 tập rỗng** cho SHA-256 `eaf0f7be3fe91a937642fa6d3932ecc61c15cbff1dbeb1f3905d2d9a81e9b598` của [cases.json](cases.json). Đây là kết quả kiểm dữ liệu chuẩn. Chỉ khi triển khai xong mới kiểm được metadata, kiểu tham số, lỗi và hành vi TDS của ba client. Chưa đối chiếu với SQL Server.

| Mã | Bốn giá trị n | Số hàng tương ứng | Cách viết đối chứng trong [READS](recheck.py) |
|---|---|---|---|
| R27 | 0, 1, 4, 9 | 0, 1, 4, 4 | JOIN rồi lấy DISTINCT khách. Hai đơn của cùng khách chỉ cho một hàng |
| R28 | 100, 103, 104, 106 | 0, 0, 1, 1 | LEFT JOIN và kiểm LineNo của PK bị bù NULL. Chỉ còn đơn 104 |
| R29 | 0, 1, 5, 6 | 0, 1, 4, 5 | JOIN và DISTINCT sản phẩm. Loại sản phẩm 5, giữ một lần sản phẩm 3 |
| R30 | 1, 2, 3, 4 | 3, 3, 1, 0 | Nối ba bảng, lọc Quantity, loại khách lặp. Ngưỡng 3 chỉ còn khách 2 |
| R31 | 100, 101, 104, 106 | 0, 1, 4, 6 | LEFT JOIN rồi COUNT(LineNo) để trả 0 cho đơn 104. `COUNT(*)` sau JOIN sẽ sai |
| R32 | 1, 2, 3, 4 | 5, 3, 1, 0 | GROUP BY OrderId, HAVING MAX(Quantity) đạt ngưỡng. Đơn 104 vắng mặt |
| R33 | 3, 4, 5, 9 | 0, 1, 2, 3 | JOIN rồi lấy DISTINCT đơn có ngày giao không vượt ngưỡng. Ngày 4 chỉ có đơn 106 |
| R34 | 100, 101, 104, 106 | 0, 1, 4, 6 | LEFT JOIN rồi MAX(DeliveredDay). Giữ cả 102, 103 và 105 với LastDay là NULL |

## Hai CTE ngoài ma trận 420 ca

Mỗi câu [T-SQL dự kiến](cte.sql) lọc ở SELECT ngoài theo `OrderId <= n` rồi sắp theo OrderId. Với mỗi ngưỡng, lấy đúng số hàng đầu trong danh sách đầy đủ đã sắp. Kiểm trực tiếp bằng hai câu PostgreSQL trong [CTES](recheck.py). Kết quả là **8/8 ca, 14 hàng, 2 tập rỗng** trên cùng fixture.

| Câu | Logic | Hàng ở n = 106 | Số hàng ở n = 100, 101, 104, 106 |
|---|---|---|---|
| T1 | Một CTE gom Shipments theo OrderId và lấy MAX(DeliveredDay) | `[[101,5],[102,null],[104,9],[106,4]]` | 0, 1, 3, 4 |
| T2 | CTE đầu loại ngày NULL. CTE sau gom theo OrderId và `COUNT(*)` | `[[101,1],[104,1],[106,1]]` | 0, 1, 2, 3 |

So T1 với R34 để phát hiện việc vô tình đổi nguồn gốc truy vấn. T1 đọc từ Shipments nên không được tạo nhóm cho 103 hoặc 105. T2 phải loại cả nhóm 102 trước phép đếm. Cột COUNT của T2 và R31 được ép về int4 khi kiểm PG. Dữ liệu nhỏ này chưa kiểm tràn.
