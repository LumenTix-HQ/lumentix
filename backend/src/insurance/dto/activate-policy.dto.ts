import { ApiProperty } from '@nestjs/swagger';
import { Matches } from 'class-validator';

export class ActivatePolicyDto {
  @ApiProperty({ description: 'Hash of the premium payment transaction' })
  @Matches(/^[0-9a-f]{64}$/i)
  transactionHash!: string;
}
