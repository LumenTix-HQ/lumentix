import { ApiProperty } from '@nestjs/swagger';
import { Matches } from 'class-validator';

export class EnableSmsMfaDto {
  @ApiProperty({
    description: 'Phone number in E.164 format',
    example: '+14155550123',
  })
  @Matches(/^\+[1-9]\d{6,14}$/, {
    message: 'phoneNumber must be in E.164 format, e.g. +14155550123',
  })
  phoneNumber!: string;
}
