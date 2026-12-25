# G8.1 · Giới hạn đầu ra và chi phí PostgreSQL

**[Luồng C](../streams/c-postgres.md#bàn-giao-g81) · Đề xuất CHG-007 cho v0.7.1.** [Hợp đồng](../contracts.md) hiện ở v0.7. Dùng mã G8 `b5d0933` và [hồ sơ tại `eaa4db2`](../g8/results.md) để tái hiện. Giữ G7 `f31d5a7` làm đối chứng PERF-08. Chỉ dùng PostgreSQL 17.12 tạm trên loopback theo [cấu hình G8](../g8/plans.md). Staging mở 0/11.

## C81.1 · LIMIT-81 trên 5 triệu Customers

**Tuần 1** dựng bộ thử trước khi ghép [V2 của B](limits.md). **Tuần 2** so cùng một đầu vào trên G8 và ứng viên. Dùng phiên đọc `posql_reader` qua TLS và giữ mặc định planner. Gọi [`fixture(cid, 5_000_000)`](../../tests/g5_load.py) trên PG riêng, kiểm tổng hàng, Id từ 1 đến 5.000.000, ba hàng mẫu, duy nhất chỉ mục PK rồi `ANALYZE`. Tách khỏi tập M một triệu đơn và khỏi lịch chấm.

1. Bổ sung ca PG trong [bộ thử Customers](../../tests/g6_pg.py) và [pagination.rs](../../crates/posql-postgres/src/pagination.rs). Lấy SQL và kiểu bind từ compiler của đúng bản. Trong phiên đo riêng, chuẩn bị nguyên câu và chạy `EXPLAIN (ANALYZE, BUFFERS, TIMING OFF, FORMAT JSON) EXECUTE`. Lưu cả cây theo mã mẫu và SHA. Không gửi 5 triệu hàng về client.
2. Đo thiếu TOP với ba cách đọc gồm không sắp xếp, theo Id và theo SortKey có NULL. Đo thêm bộ lọc Id trả đúng 1.000 hoặc 1.001 hàng, TOP hằng 1.001, 1.002 và 2.147.483.647 có khóa Id. Đối chiếu TOP hợp lệ từ 0 tới 1.000 và TOP tham số theo [ma trận B81.2](limits.md). Với dữ liệu đủ lớn, mọi nhánh V2 phải có Limit ở gốc, chạy một lần, trả đúng 1.001 hàng. Nếu lọc còn ít hơn, trả đúng số khớp. Giữ giới hạn nhỏ hơn của TOP.
3. Ghi riêng số hàng ở gốc và từng nút quét. Lưu `Actual Rows`, `Actual Loops`, `Rows Removed by Filter`, phương thức sắp xếp và số worker. Số hàng qua nút quét ước theo trung bình mỗi vòng nhân số vòng, có sai số làm tròn. Không cộng lại số worker đã tính trong nút song song. Lấy hit/read và số khối tạm ở gốc, tránh cộng chồng các nút con.

**Bàn giao `plans/limits.json`.** Ghi cùng phiên bản, cấu hình, băm SQL, số hàng kỳ vọng và số thực tế. [Phép đo PG trước G8.1](baseline/pg-review.json) cho thấy thêm `LIMIT 1001` làm truy vấn không sắp xếp giảm từ 5 triệu xuống 1.001 hàng quét. Với SortKey, cả hai phía vẫn quét xấp xỉ 5 triệu hàng dù số khối ghi tạm giảm từ 45.606 về 0. Cần đo lại trên ứng viên. Chỉ chấm số hàng đầu ra và tính đúng của dữ liệu. Không đặt ngưỡng cho số hàng quét, thời gian hoặc phương thức sắp xếp của bộ này.

## C81.2 · Lỗi muộn và giao dịch

**Tuần 1** chốt các ca biên và lỗi muộn. **Tuần 2** sau khi D thêm `posql_core::MAX_ROWS: usize = 1_000`, C bỏ hằng trùng trong [executor](../../crates/posql-postgres/src/lib.rs). Giữ kiểm tra độc lập tại `forward_rows` ngay cả khi B đã giới hạn SQL. Dùng hàng ngắn, kiểu hợp lệ, tổng byte dưới ngưỡng và chạy cả hai hồ sơ. A/D đối chiếu [PageChecks](../../tests/clients/dotnet/PageChecks.cs) với số hàng thực qua kênh và trạng thái [ReadTransaction](../../crates/posql-postgres/src/transaction.rs).

| Ca | Điều kiện đạt |
|---|---|
| 0, 1, 999, 1.000 hàng | Đủ hàng, đúng metadata, COMMIT và hoàn tất TDS. Lệnh tiếp theo trên cùng phiên thành công |
| Hơn 1.000 hàng, không TOP hoặc TOP hằng lớn | Đọc hàng thứ 1.001 để phát hiện tràn, chỉ gửi 1.000 hàng, trả `TOO_LARGE` và ROLLBACK. SqlClient nhận lỗi muộn 50002 và phiên đóng. Không xác nhận thành công hay cập nhật mốc trang |
| Dữ liệu có thứ tự | So từng ô khi có khóa phân xử. Với SortKey trùng, kiểm nhóm, chiều, NULL và tính hợp lệ của từng hàng. Thiếu ORDER BY thì kiểm số lượng và miền dữ liệu |
| Sai quyền, OID thay đổi, hủy hoặc mất client | Chạy lại DATA-08 và CAN-08. Kiểm catalog trên mỗi lệnh, bỏ cache khi lỗi, chờ dọn giao dịch trước lần dùng lại, loại phiên nếu dọn thất bại. Giữ các đường lỗi sớm và giới hạn byte hiện hành |

**Bàn giao `plans/overflow.json`.** Ghi số hàng, mã kết thúc, thay đổi mốc, kết quả giao dịch và thời gian dọn theo ca. Đối chiếu bộ đếm của A với PG. Sau khi đóng client, yêu cầu 0 phiên và 0 khóa thử trong 5 giây. Mở phiên mới và đọc lại trang hợp lệ. Không thay số ô cache, sức chứa kênh hoặc hạn truy vấn.

## C81.3 · PROOF-81, DATA-08 và PLAN-08

**Tuần 1** chốt băm cùng B/D. **Tuần 2** bổ sung cách lấy chuỗi thật từ [pg_load](../../crates/posql-postgres/examples/pg_load.rs) và [sales_load](../../crates/posql-postgres/examples/sales_load.rs) ngoài cửa sổ đo. **Tuần 3** kiểm lại trên đúng binary và SHA ứng viên. Đối chứng viết tay độc lập với compiler. Băm SHA-256 trên byte UTF-8 sau ghép câu, trước khi gửi cho driver. Giữ mọi khoảng trắng, không thêm LF. Bảng là giá trị suy ra từ nguồn G8 để đối chiếu khi triển khai.

| Mẫu trực tiếp | Byte | SHA-256 |
|---|---:|---|
| small | 19 | `4eae9974273c3779feb0faf1b496e6a59e5c79bcdc6f29a9f0e8ef776102c949` |
| large | 99 | `5c9271684f97dce859a31235b586efcab3925b7e3cb069b2cb1f16fb9c429434` |
| K1 | 139 | `645ad565f49d80cb71140da75bc1af0cffa40389577085602ed0cd1df1f759df` |
| J1 | 297 | `6f4acc4664941ab8b7c61cb30575eb1ac235bb18093908e876e60de110928640` |
| J2 | 328 | `b90f0f35cabd48538e825dfb97918bd7bbaaf513ba10eea5df7a8fd5d0ebf2c7` |

- Giao `plans/direct-sql.json` cho D với tên mẫu, số byte, băm SQL, thứ tự kiểu bind, băm binary và SHA nguồn. B giao danh sách riêng cho `QueryPlan.sql`. J1/J2 của compiler G8 dài 289/320 byte do khác khoảng trắng. D kiểm thiếu mẫu, lặp mẫu, đổi một khoảng trắng hoặc sai binary đều phải bị phát hiện. Giữ nguyên hai đối chứng PG và G5 của REG-08. Chỉ câu Customers thiếu TOP ở 9 đường ứng viên trong bộ ba 27 đường đổi SQL.
- Chạy lại [DATA-08 và PLAN-08](../g8/plans.md) với [bộ M](../../tests/g7_pg.py) và [statement thật](../../crates/posql-postgres/src/sales/plans.rs). Giữ bốn trang J1/J2 cỡ 256 và 1.000, đầu và sau 500.000, đủ 2.512 hàng và bốn băm trang mỗi bản. Cả bốn cây ứng viên phải có 0 Sort và 0 Incremental Sort trên mọi nhánh. Ghi cả G7, giữ phép kiểm [bộ đọc cây](../../tests/test_g8_pg.py). Cho phép Sort trên L có 2.501 hàng.
- Kiểm lại trên phiên đã làm nóng, ghi chênh lệch `custom_plans` và `generic_plans`, lượt chuẩn bị, tái sử dụng và bộ đệm. Tách riêng phép đo bổ sung khỏi bốn trang chuẩn chạy ở `plan_cache_mode=auto`. Không ép planner hoặc thêm chỉ mục khi chấm.

## C81.4 · PERF-08 và LOG-81

**Tuần 1** chẩn đoán [ba cặp trượt G8](../g8/results.md) theo đúng thứ tự và số phiên cùng D. **Tuần 2** ghép bộ ghi của A, đo lại từng thay đổi riêng. V2 giữ nguyên SQL và bind của ba nhóm này.

| Nhóm | Cặp G8 | Kiểm trên mỗi lượt đọc hết 2.501 hàng |
|---|---:|---|
| Customers 1.000, 1 phiên | 2 | 4 RPC tới trang rỗng. Tách trang đầu, trang tiếp, thời gian lấy hàng đầu và chờ gửi |
| Sales 256, 1 phiên | 3 | 12 lệnh gồm K1 rồi J1/J2 tới trang rỗng. So số lần chuẩn bị cho từng mẫu và thời gian kiểm catalog |
| Sales 256, 10 phiên | 1 | Giữ cùng 12 lệnh mỗi lượt. So phân bố theo phiên, worker, CPU và bộ đệm khi chuyển từ 1 sang 10 phiên |

1. Ở [profile.rs](../../crates/posql-postgres/src/profile.rs), dùng giao diện gửi sự kiện không chờ theo [LOG-81](operations.md) của A/D. Giữ định dạng và trường `profile=pg`, gồm `catalog_hit` và `select_hit`. Ngoài phép chấm, sau khi bộ ghi xử lý hết trong hạn, số bản ghi PG phải khớp số lần executor hoàn tất thành công khi bật chẩn đoán. Đối chiếu số lệnh theo mẫu. Thiếu bản ghi, có lỗi ghi hoặc bỏ mẫu thì lưu sai lệch và đánh dấu phép chẩn đoán không hợp lệ.
2. So thời gian khóa, catalog, chuẩn bị, hàng đầu, đọc, giải mã, chờ kênh và kết thúc giao dịch với số liệu compile, ghi TDS/TLS và CPU của A/B/D. Các khoảng có thể chồng lấn. Không cộng các p95. Tắt profiling và bỏ EXPLAIN khỏi lịch chấm.
3. [Lần làm nóng M bị gián đoạn](../evidence/g8/b5d0933/lab-20261224/perf/interrupted/million-initial/reason.json) dừng ở G7/G7 trước đường hoàn tất đầu tiên. Chưa biết nguyên nhân. Trong [bộ quan sát](../../tests/g8_load.py), tách các điều kiện đổi backend, thiếu TLS và vượt ngân sách. So tập PID phiên client trong bộ nhớ với `pg_stat_ssl`, tách worker song song, probe và kênh hủy. Ghi số lượng, cờ từng điều kiện, giai đoạn và thời điểm. Không lưu PID thô hay nội dung truy vấn. Dừng và lưu lượt dở nếu vi phạm.

**Tuần 3.** Giao `diagnosis/pg.json` và hồ sơ từng bước cho D theo thư mục mỗi lần chạy. D chỉ quyết định theo [lịch 207 đường](performance.md) và [ma trận nghiệm thu](acceptance.md) trên một SHA sạch. Giữ riêng mọi lần đo thăm dò và kết quả cũ. Nếu chưa đủ bằng chứng, ghi rõ mã còn mở và giữ G7 làm mốc lab.
