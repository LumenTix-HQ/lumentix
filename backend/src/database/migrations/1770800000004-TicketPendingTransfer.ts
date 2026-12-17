import { MigrationInterface, QueryRunner } from 'typeorm';

export class TicketPendingTransfer1770800000004 implements MigrationInterface {
  async up(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(
      'ALTER TABLE IF EXISTS "tickets" ADD COLUMN IF NOT EXISTS "pendingTransfer" jsonb',
    );
  }

  async down(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(
      'ALTER TABLE IF EXISTS "tickets" DROP COLUMN IF EXISTS "pendingTransfer"',
    );
  }
}
