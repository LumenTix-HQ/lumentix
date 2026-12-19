import { ApiProperty } from '@nestjs/swagger';
import { IsNotEmpty, IsString, Length } from 'class-validator';

export class MfaCodeDto {
  @ApiProperty({
    description:
      'A 6-digit code from the authenticator app or SMS, or an unused backup code',
    example: '123456',
  })
  @IsString()
  @IsNotEmpty()
  @Length(6, 16)
  code!: string;
}
