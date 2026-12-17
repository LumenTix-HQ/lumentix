import { MigrationInterface, QueryRunner } from 'typeorm';

export class TicketPaymentId1770800000003 implements MigrationInterface {
  async up(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(
      'ALTER TABLE IF EXISTS "tickets" ADD COLUMN IF NOT EXISTS "paymentId" uuid',
    );
    // Drop whatever unique constraint or index sits on transactionHash alone.
    await queryRunner.query(`
      DO $$
      DECLARE item record;
      BEGIN
        FOR item IN
          SELECT i.relname AS index_name, c.conname AS constraint_name
          FROM pg_index x
          JOIN pg_class t ON t.oid = x.indrelid AND t.relname = 'tickets'
          JOIN pg_class i ON i.oid = x.indexrelid
          JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = x.indkey[0]
          LEFT JOIN pg_constraint c ON c.conindid = x.indexrelid
          WHERE x.indisunique AND x.indnatts = 1 AND a.attname = 'transactionHash'
        LOOP
          IF item.constraint_name IS NOT NULL THEN
            EXECUTE format('ALTER TABLE "tickets" DROP CONSTRAINT %I', item.constraint_name);
          ELSE
            EXECUTE format('DROP INDEX %I', item.index_name);
          END IF;
        END LOOP;
      END $$;
    `);
    await queryRunner.query(`
      UPDATE "tickets" t SET "paymentId" = p."id"::text::uuid
      FROM "payments" p
      WHERE t."paymentId" IS NULL AND p."transactionHash" = t."transactionHash"
    `);
    await queryRunner.query(
      'CREATE UNIQUE INDEX IF NOT EXISTS "UQ_tickets_payment_event" ON "tickets" ("paymentId", "eventId")',
    );
  }

  async down(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query('DROP INDEX IF EXISTS "UQ_tickets_payment_event"');
    await queryRunner.query(
      'ALTER TABLE IF EXISTS "tickets" DROP COLUMN IF EXISTS "paymentId"',
    );
  }
}
